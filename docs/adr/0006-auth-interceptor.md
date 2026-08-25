# ADR-0006: OIDC bearer interceptor on the gRPC services

Status: Accepted

Date: 2026-08-22

## Context

The server exposes `WorldService` and `LobbyService` publicly. Commands mutate
the authoritative world, so callers must be authenticated and `Apply` must be
authorized per-entity (issue #20), but per-method auth logic scattered through
each RPC handler invites drift — one unguarded method leaks the whole sim.

## Decision

Enforce authentication once, at the transport layer: a Tonic interceptor
(`AuthInterceptor`, `hakurei-server/src/bootstrap.rs`) validates the OIDC bearer
token (JWKS via `auth.rs`) on every call before it reaches a handler. Handlers
receive the verified subject as request metadata (`auth::require_subject`) and
perform only _authorization_ (ownership checks). Dev mode (`SSO_ISSUER_URL`
unset) issues a guest subject; `SSO_FAIL_CLOSED=1` (#19) makes JWKS load failure
refuse startup instead of failing open.

## Consequences

- New services get auth for free by joining the same interceptor; forgetting it
  is the exception, not the default.
- Authorization stays explicit per-RPC — the interceptor answers "who", not "may
  they touch this entity".
- The client mirrors this with its own interceptor attaching the token
  (`hakurei-app/src/net.rs::auth_interceptor`); token lifecycle is issue #28's
  scope.
