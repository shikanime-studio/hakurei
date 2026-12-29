//! One span and one measured duration for every gRPC call, after OpenTelemetry's
//! semantic conventions for RPC.

use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use futures::future::BoxFuture;
use http::{HeaderMap, Request, Response};
use http_body::{Frame, SizeHint};
use opentelemetry::metrics::Histogram;
use opentelemetry::{KeyValue, global};
use opentelemetry_http::{HeaderExtractor, HeaderInjector};
use tonic::body::Body;
use tonic::metadata::MetadataMap;
use tonic::{Code, Status};
use tower_layer::Layer;
use tower_service::Service;
use tracing::field::Empty;
use tracing::{Instrument, Span};
use tracing_opentelemetry::OpenTelemetrySpanExt;

/// The upper bounds in seconds that the conventions ask for.
const BOUNDS: [f64; 14] = [
    0.005, 0.01, 0.025, 0.05, 0.075, 0.1, 0.25, 0.5, 0.75, 1.0, 2.5, 5.0, 7.5, 10.0,
];

/// Let the receiver of these headers continue the trace of the current span.
pub(crate) fn continue_trace(metadata: &mut MetadataMap) {
    let mut headers = std::mem::take(metadata).into_headers();
    let context = Span::current().context();
    global::get_text_map_propagator(|p| {
        p.inject_context(&context, &mut HeaderInjector(&mut headers));
    });
    *metadata = MetadataMap::from_headers(headers);
}

/// Kubernetes calls it every few seconds, which would drown the calls of players.
const HEALTH: &str = "/grpc.health.v1.Health/";

/// Observes the calls of the services beneath it.
#[derive(Clone)]
pub(crate) struct Observe {
    duration: Histogram<f64>,
    answer_for: Duration,
}

impl Observe {
    /// `answer_for` is when the server gives up on a call that it hasn't answered.
    pub fn new(answer_for: Duration) -> Self {
        let duration = global::meter("gameserver")
            .f64_histogram("rpc.server.call.duration")
            .with_unit("s")
            .with_description("Measures the duration of an incoming Remote Procedure Call (RPC).")
            .with_boundaries(BOUNDS.to_vec())
            .build();
        Self {
            duration,
            answer_for,
        }
    }
}

impl<S> Layer<S> for Observe {
    type Service = Observed<S>;

    fn layer(&self, inner: S) -> Observed<S> {
        let observe = self.clone();
        Observed { inner, observe }
    }
}

#[derive(Clone)]
pub(crate) struct Observed<S> {
    inner: S,
    observe: Observe,
}

impl<S, B> Service<Request<B>> for Observed<S>
where
    S: Service<Request<B>, Response = Response<Body>>,
    S::Future: Send + 'static,
{
    type Response = Response<Body>;
    type Error = S::Error;
    type Future = BoxFuture<'static, Result<Self::Response, S::Error>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), S::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, request: Request<B>) -> Self::Future {
        if request.uri().path().starts_with(HEALTH) {
            return Box::pin(self.inner.call(request));
        }
        let mut call = Call::begin(&request, self.observe.clone());
        let answer = {
            let _in = call.span.enter();
            self.inner.call(request)
        };
        Box::pin(async move {
            let answer = answer.instrument(call.span.clone()).await?;
            call.answered = true;
            call.read_status(answer.headers());
            Ok(answer.map(|body| Body::new(ObservedBody { body, call })))
        })
    }
}

/// A call that is recorded when it is dropped. For a stream, that is when the
/// stream ends.
struct Call {
    span: Span,
    method: String,
    start: Instant,
    observe: Observe,
    /// Whether the server has begun to answer.
    answered: bool,
    /// `None` until the answer is complete. If that never happens, the client left
    /// or the server gave up.
    code: Option<Code>,
}

impl Call {
    fn begin<B>(request: &Request<B>, observe: Observe) -> Self {
        let method = request.uri().path().trim_start_matches('/').to_string();
        let span = tracing::info_span!(
            "rpc",
            otel.name = method,
            otel.kind = "server",
            otel.status_code = Empty,
            rpc.system.name = "grpc",
            rpc.method = method,
            rpc.response.status_code = Empty,
            error.type = Empty,
        );
        let caller =
            global::get_text_map_propagator(|p| p.extract(&HeaderExtractor(request.headers())));
        // Fails if nothing exports spans, and then nobody needs the caller.
        let _ = span.set_parent(caller);
        Self {
            span,
            method,
            start: Instant::now(),
            observe,
            answered: false,
            code: None,
        }
    }

    /// Whether the server took so long that it dropped the call.
    fn gave_up(&self) -> bool {
        !self.answered && self.start.elapsed() >= self.observe.answer_for
    }

    /// The status is in the trailers, or in the headers of an answer without a
    /// body.
    fn read_status(&mut self, headers: &HeaderMap) {
        let Some(status) = Status::from_header_map(headers) else {
            return;
        };
        self.code = Some(status.code());
        // Tonic's answer to a method that does not exist. Anybody can ask for any
        // name, so it must not become a time series.
        if status.code() == Code::Unimplemented && status.message().is_empty() {
            self.method = "_OTHER".into();
            self.span.record("otel.name", "_OTHER");
            self.span.record("rpc.method", "_OTHER");
        }
    }
}

impl Drop for Call {
    fn drop(&mut self) {
        let code = self.code.unwrap_or(Code::Cancelled);
        let name = name(code);
        let mut labels = vec![
            KeyValue::new("rpc.system.name", "grpc"),
            KeyValue::new("rpc.method", std::mem::take(&mut self.method)),
            KeyValue::new("rpc.response.status_code", name.clone()),
        ];
        self.span.record("rpc.response.status_code", &name);
        let took = self.start.elapsed();
        let gave_up = self.gave_up();
        if gave_up || is_error(code) {
            let error = if gave_up { "timeout".into() } else { name };
            self.span.record("error.type", &error);
            self.span.record("otel.status_code", "ERROR");
            labels.push(KeyValue::new("error.type", error));
        }
        self.observe.duration.record(took.as_secs_f64(), &labels);
    }
}

/// Which codes are the server's fault. The others tell the client that it asked
/// for something it cannot have.
fn is_error(code: Code) -> bool {
    matches!(
        code,
        Code::Unknown
            | Code::DeadlineExceeded
            | Code::Unimplemented
            | Code::Internal
            | Code::Unavailable
            | Code::DataLoss
    )
}

/// The name of a code in the gRPC specification, such as `NOT_FOUND`.
fn name(code: Code) -> String {
    if code == Code::Ok {
        return "OK".into();
    }
    let mut name = String::new();
    for letter in format!("{code:?}").chars() {
        if letter.is_uppercase() && !name.is_empty() {
            name.push('_');
        }
        name.push(letter.to_ascii_uppercase());
    }
    name
}

struct ObservedBody {
    body: Body,
    call: Call,
}

impl http_body::Body for ObservedBody {
    type Data = <Body as http_body::Body>::Data;
    type Error = Status;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Status>>> {
        let this = self.get_mut();
        let _in = this.call.span.clone().entered();
        let frame = Pin::new(&mut this.body).poll_frame(cx);
        if let Poll::Ready(Some(Ok(frame))) = &frame
            && let Some(trailers) = frame.trailers_ref()
        {
            this.call.read_status(trailers);
        }
        frame
    }

    fn is_end_stream(&self) -> bool {
        self.body.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.body.size_hint()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_that_took_too_long_is_an_error() {
        let request = Request::builder().uri("/a.B/C").body(()).unwrap();
        for (answer_for, answered, late) in [
            (Duration::ZERO, false, true),
            (Duration::ZERO, true, false),
            (Duration::from_secs(60), false, false),
        ] {
            let mut call = Call::begin(&request, Observe::new(answer_for));
            call.answered = answered;
            assert_eq!(call.gave_up(), late);
        }
    }

    #[test]
    fn codes_are_named_as_in_the_specification() {
        assert_eq!(name(Code::Ok), "OK");
        assert_eq!(name(Code::NotFound), "NOT_FOUND");
        assert_eq!(name(Code::DeadlineExceeded), "DEADLINE_EXCEEDED");
    }
}
