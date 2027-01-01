//! OIDC bearer-token auth for the world service (issue #9).
//!
//! The server validates ID tokens from a configured IdP against its JWKS. They
//! are signed with RS256, or with EdDSA as accounts.shikanime.studio does.
//! `Apply`/`Watch`/`Reset` require `authorization: Bearer <id_token>`;
//! `Keepalive` stays open for liveness probing (ADR-006). When no issuer is
//! configured (dev mode) every request passes through so the offline demo keeps
//! working.

use tonic::{Request, Status};

/// Claims the server extracts from a validated ID token. Only `sub` drives
/// authorization; `preferred_username` is deserialized so unknown-issuer
/// tokens with required claims still parse, but the server never uses it.
#[derive(Debug, Clone, serde::Deserialize)]
struct Claims {
    sub: String,
    #[serde(default)]
    #[allow(dead_code)]
    preferred_username: Option<String>,
}

/// A public key of the IdP, and the one algorithm it signs with. That comes from
/// the key and never from the token, which anybody can write.
#[derive(Clone)]
pub struct VerifyingKey {
    pub id: Option<String>,
    pub key: jsonwebtoken::DecodingKey,
    pub algorithm: jsonwebtoken::Algorithm,
}

/// Validates ID tokens against a cached JWKS (keys rotate rarely; reload
/// requires a server restart).
#[derive(Clone)]
pub struct JwtValidator {
    keys: Vec<(VerifyingKey, jsonwebtoken::Validation)>,
}

impl JwtValidator {
    /// Build a validator from a raw JWKS document (no network; testable).
    pub fn from_jwks(jwks: &str, issuer: &str, audience: &str) -> Result<Self, String> {
        let set: jsonwebtoken::jwk::JwkSet =
            serde_json::from_str(jwks).map_err(|e| format!("bad JWKS: {e}"))?;
        let mut keys = Vec::new();
        for jwk in &set.keys {
            // A key of another kind signs none of the tokens we accept.
            let Some(algorithm) = algorithm_of(jwk) else {
                continue;
            };
            keys.push(VerifyingKey {
                id: jwk.common.key_id.clone(),
                key: jsonwebtoken::DecodingKey::from_jwk(jwk)
                    .map_err(|e| format!("bad JWK: {e}"))?,
                algorithm,
            });
        }
        if keys.is_empty() {
            return Err("JWKS has no RSA or Ed25519 keys".into());
        }
        Ok(Self::from_keys(keys, issuer, audience))
    }

    /// Build a validator from pre-parsed keys (tests).
    pub fn from_keys(keys: Vec<VerifyingKey>, issuer: &str, audience: &str) -> Self {
        // jsonwebtoken resolves its process-level CryptoProvider lazily; on
        // windows-gnu that resolution fails with no provider installed. Install
        // the pure-Rust one explicitly before the first JWT use (#344).
        let _ = jsonwebtoken::crypto::rust_crypto::DEFAULT_PROVIDER.install_default();
        let keys = keys
            .into_iter()
            .map(|key| {
                let mut validation = jsonwebtoken::Validation::new(key.algorithm);
                validation.set_issuer(&[issuer.to_string()]);
                validation.set_audience(&[audience.to_string()]);
                (key, validation)
            })
            .collect();
        Self { keys }
    }

    /// Fetch the IdP's JWKS via OIDC discovery.
    pub async fn from_issuer(issuer: &str, audience: &str) -> Result<Self, String> {
        let jwks_uri = discovery_jwks_uri(issuer).await?;
        let body = reqwest::get(&jwks_uri)
            .await
            .map_err(|e| format!("jwks fetch {jwks_uri}: {e}"))?
            .text()
            .await
            .map_err(|e| format!("jwks body: {e}"))?;
        Self::from_jwks(&body, issuer, audience)
    }

    /// Validate a bearer token, returning the `sub` claim.
    pub fn validate(&self, token: &str) -> Result<String, String> {
        let header =
            jsonwebtoken::decode_header(token).map_err(|e| format!("token header: {e}"))?;
        // Prefer the key named by `kid`; fall back to trying every key.
        let named = |key: &VerifyingKey| key.id == header.kid;
        let is_named = self.keys.iter().any(|(key, _)| named(key));
        for (key, validation) in &self.keys {
            if is_named && !named(key) {
                continue;
            }
            if let Ok(data) = jsonwebtoken::decode::<Claims>(token, &key.key, validation) {
                return Ok(data.claims.sub);
            }
        }
        Err("token failed validation".into())
    }
}

/// What this key signs with, or none for a kind of key we do not accept.
fn algorithm_of(jwk: &jsonwebtoken::jwk::Jwk) -> Option<jsonwebtoken::Algorithm> {
    use jsonwebtoken::jwk::{AlgorithmParameters, EllipticCurve};
    match &jwk.algorithm {
        AlgorithmParameters::RSA(_) => Some(jsonwebtoken::Algorithm::RS256),
        AlgorithmParameters::OctetKeyPair(pair) if pair.curve == EllipticCurve::Ed25519 => {
            Some(jsonwebtoken::Algorithm::EdDSA)
        }
        _ => None,
    }
}

/// Resolve `jwks_uri` from the issuer's discovery document; fall back to the
/// well-known path when the document omits it.
async fn discovery_jwks_uri(issuer: &str) -> Result<String, String> {
    let discovery_url = format!("{issuer}/.well-known/openid-configuration");
    let body = reqwest::get(&discovery_url)
        .await
        .map_err(|e| format!("discovery {discovery_url}: {e}"))?
        .text()
        .await
        .map_err(|e| format!("discovery body: {e}"))?;
    let doc: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("discovery json: {e}"))?;
    if let Some(uri) = doc.get("jwks_uri").and_then(|v| v.as_str()) {
        return Ok(uri.to_string());
    }
    Ok(format!("{issuer}/.well-known/jwks.json"))
}

/// Auth policy. `None` validator = dev mode: every request passes through.
#[derive(Clone, Default)]
pub struct Auth {
    validator: Option<JwtValidator>,
}

/// Subject inserted into request extensions in dev mode so gated handlers
/// pass without a token.
const DEV_SUBJECT: &str = "dev";

impl Auth {
    /// Build from `SSO_ISSUER_URL` + `SSO_CLIENT_ID`. When either is missing
    /// (dev mode) or the JWKS cannot be loaded, auth is disabled **unless**
    /// `SSO_FAIL_CLOSED=1` is set — then a JWKS load failure returns an error
    /// so the server refuses to start in an unauthenticated state (issue #19).
    pub async fn from_env() -> Result<Self, String> {
        let (issuer, client_id) = match (
            std::env::var("SSO_ISSUER_URL"),
            std::env::var("SSO_CLIENT_ID"),
        ) {
            (Ok(i), Ok(c)) if !i.is_empty() && !c.is_empty() => (i, c),
            _ => return Ok(Self { validator: None }),
        };
        match JwtValidator::from_issuer(&issuer, &client_id).await {
            Ok(validator) => Ok(Self {
                validator: Some(validator),
            }),
            Err(e) => {
                if std::env::var("SSO_FAIL_CLOSED")
                    .map(|v| v == "1")
                    .unwrap_or(false)
                {
                    return Err(format!(
                        "auth: JWKS load failed and SSO_FAIL_CLOSED is set: {e}"
                    ));
                }
                eprintln!("auth: WARNING jwks load failed, auth disabled: {e}");
                Ok(Self { validator: None })
            }
        }
    }

    /// Tonic interceptor. On success inserts the `sub` claim (or `dev` in
    /// dev mode) into request extensions — gated handlers require it, while
    /// `Keepalive` stays open. A present-but-invalid token is always
    /// rejected.
    pub fn interceptor(
        &self,
    ) -> impl FnMut(Request<()>) -> Result<Request<()>, Status> + Send + Clone + 'static + use<>
    {
        let validator = self.validator.clone();
        move |mut req: Request<()>| {
            let Some(validator) = &validator else {
                // Dev mode: honor a client-provided subject extension when
                // present (used by multi-client e2e tests where each
                // BattleClient carries its own subject), otherwise default to
                // "dev" so unauthenticated single-client demos keep working.
                // Dev mode prefers an explicit client subject. Extensions do
                // not cross the wire, so multi-subject e2e clients send the
                // `x-hakurei-subject` metadata header; in-process callers
                // (tests driving services directly) use the extension.
                let meta_subject = req
                    .metadata()
                    .get("x-hakurei-subject")
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.to_string());
                let subject = meta_subject.or_else(|| req.extensions().get::<String>().cloned());
                match subject {
                    Some(s) => {
                        req.extensions_mut().insert(s);
                    }
                    None => {
                        req.extensions_mut().insert(DEV_SUBJECT.to_string());
                    }
                }
                return Ok(req); // dev mode
            };
            let Some(token) = bearer_token(req.metadata()) else {
                return Ok(req); // no token: handler decides (Keepalive open)
            };
            match validator.validate(&token) {
                Ok(sub) => {
                    req.extensions_mut().insert(sub);
                    Ok(req)
                }
                Err(_) => Err(Status::unauthenticated("invalid bearer token")),
            }
        }
    }
}

/// Require an authenticated subject (inserted by [`Auth::interceptor`]).
/// Call from every handler except `Keepalive`.
pub fn require_subject<T>(req: &Request<T>) -> Result<String, Status> {
    req.extensions()
        .get::<String>()
        .cloned()
        .ok_or_else(|| Status::unauthenticated("authentication required"))
}

/// Extract the token from an `authorization: Bearer <token>` header.
fn bearer_token(metadata: &tonic::metadata::MetadataMap) -> Option<String> {
    let value = metadata.get("authorization")?.to_str().ok()?;
    value.strip_prefix("Bearer ").map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsonwebtoken::{EncodingKey, Header};
    use rsa::pkcs8::{EncodePrivateKey, EncodePublicKey, LineEnding};
    use rsa::traits::PublicKeyParts;
    use rsa::{RsaPrivateKey, RsaPublicKey};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn keypair() -> (EncodingKey, RsaPublicKey) {
        let mut rng = rand::rng();
        let priv_key = RsaPrivateKey::new(&mut rng, 2048).unwrap();
        let enc =
            EncodingKey::from_rsa_pem(priv_key.to_pkcs8_pem(LineEnding::LF).unwrap().as_bytes())
                .unwrap();
        (enc, RsaPublicKey::from(&priv_key))
    }

    fn signing_key() -> EncodingKey {
        keypair().0
    }

    fn validator(pub_key: &RsaPublicKey) -> JwtValidator {
        let dec = jsonwebtoken::DecodingKey::from_rsa_pem(
            pub_key
                .to_public_key_pem(LineEnding::LF)
                .unwrap()
                .as_bytes(),
        )
        .unwrap();
        JwtValidator::from_keys(
            vec![VerifyingKey {
                id: Some("test-1".into()),
                key: dec,
                algorithm: jsonwebtoken::Algorithm::RS256,
            }],
            "https://issuer.test",
            "hakurei",
        )
    }

    fn claims(now: u64) -> serde_json::Value {
        serde_json::json!({
            "iss": "https://issuer.test",
            "aud": "hakurei",
            "sub": "player-42",
            "preferred_username": "reimu",
            "exp": now + 3600,
            "iat": now,
        })
    }

    fn sign(payload: &serde_json::Value, key: &EncodingKey) -> String {
        let mut header = Header::new(jsonwebtoken::Algorithm::RS256);
        header.kid = Some("test-1".into());
        jsonwebtoken::encode(&header, payload, key).unwrap()
    }

    fn now() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }

    #[test]
    fn valid_token_yields_subject() {
        let (key, pub_key) = keypair();
        let v = validator(&pub_key);
        let token = sign(&claims(now()), &key);
        assert_eq!(v.validate(&token).unwrap(), "player-42");
    }

    #[test]
    fn tampered_token_rejected() {
        let (key, pub_key) = keypair();
        let v = validator(&pub_key);
        let mut token = sign(&claims(now()), &key);
        let last = token.len() - 1;
        token.replace_range(
            last..,
            &(if token.ends_with('a') { "b" } else { "a" }.to_string()),
        );
        assert!(v.validate(&token).is_err());
    }

    #[test]
    fn expired_token_rejected() {
        let (key, pub_key) = keypair();
        let v = validator(&pub_key);
        let mut c = claims(now());
        // Beyond jsonwebtoken's default 60s leeway.
        c["exp"] = serde_json::json!(now() - 300);
        assert!(v.validate(&sign(&c, &key)).is_err());
    }

    #[test]
    fn wrong_audience_rejected() {
        let (key, pub_key) = keypair();
        let v = validator(&pub_key);
        let mut c = claims(now());
        c["aud"] = serde_json::json!("other-app");
        assert!(v.validate(&sign(&c, &key)).is_err());
    }

    #[test]
    fn wrong_issuer_rejected() {
        let (key, pub_key) = keypair();
        let v = validator(&pub_key);
        let mut c = claims(now());
        c["iss"] = serde_json::json!("https://evil.test");
        assert!(v.validate(&sign(&c, &key)).is_err());
    }

    #[test]
    fn from_jwks_roundtrip() {
        let (key, pub_key) = keypair();
        let n = base64::Engine::encode(
            &base64::engine::general_purpose::URL_SAFE_NO_PAD,
            pub_key.n().to_be_bytes(),
        );
        let e = base64::Engine::encode(
            &base64::engine::general_purpose::URL_SAFE_NO_PAD,
            pub_key.e().to_be_bytes(),
        );
        let jwks = format!(
            r#"{{"keys":[{{"kty":"RSA","use":"sig","alg":"RS256","kid":"test-1","n":"{n}","e":"{e}"}}]}}"#
        );
        let v = JwtValidator::from_jwks(&jwks, "https://issuer.test", "hakurei").unwrap();
        assert_eq!(
            v.validate(&sign(&claims(now()), &key)).unwrap(),
            "player-42"
        );
    }

    /// The key pair of RFC 8037, appendix A.
    const ED25519_PUBLIC: &str = "11qYAYKxCrfVS_7TyWQHOg7hcvPapiMlrwIaaPcHURo";
    const ED25519_PRIVATE: &str = "-----BEGIN PRIVATE KEY-----\n\
        MC4CAQAwBQYDK2VwBCIEIJ1hsZ3v/VpguoRK9JLsLMREScVpezJpGXA7rAMcrn9g\n\
        -----END PRIVATE KEY-----\n";

    fn ed25519_validator() -> JwtValidator {
        // As accounts.shikanime.studio lists its key, after one for encryption.
        let jwks = format!(
            r#"{{"keys":[
              {{"kty":"EC","crv":"P-256","use":"enc","kid":"other",
                "x":"f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU",
                "y":"x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0"}},
              {{"kty":"OKP","crv":"Ed25519","alg":"EdDSA","kid":"test-1",
                "x":"{ED25519_PUBLIC}"}}]}}"#
        );
        JwtValidator::from_jwks(&jwks, "https://issuer.test", "hakurei").unwrap()
    }

    #[test]
    fn ed25519_token_yields_subject() {
        let v = ed25519_validator();
        let key = EncodingKey::from_ed_pem(ED25519_PRIVATE.as_bytes()).unwrap();
        let mut header = Header::new(jsonwebtoken::Algorithm::EdDSA);
        header.kid = Some("test-1".into());
        let sign =
            |claims: serde_json::Value| jsonwebtoken::encode(&header, &claims, &key).unwrap();
        assert_eq!(v.validate(&sign(claims(now()))).unwrap(), "player-42");

        let mut other = claims(now());
        other["aud"] = serde_json::json!("other-app");
        assert!(v.validate(&sign(other)).is_err());
    }

    /// Anybody knows the public key, so it must never do as a shared secret.
    #[test]
    fn token_cannot_choose_its_algorithm() {
        let v = ed25519_validator();
        let mut header = Header::new(jsonwebtoken::Algorithm::HS256);
        header.kid = Some("test-1".into());
        let key = EncodingKey::from_secret(ED25519_PUBLIC.as_bytes()).unwrap();
        let forged = jsonwebtoken::encode(&header, &claims(now()), &key).unwrap();
        assert!(v.validate(&forged).is_err());
        assert!(v.validate(&sign(&claims(now()), &signing_key())).is_err());
    }

    #[test]
    fn interceptor_inserts_subject_but_leaves_keepalive_optional() {
        let (key, pub_key) = keypair();
        let auth = Auth {
            validator: Some(validator(&pub_key)),
        };
        let mut interceptor = auth.interceptor();

        // No token: passes through; the handler decides (Keepalive open).
        let req = interceptor(Request::new(())).unwrap();
        assert!(req.extensions().get::<String>().is_none());

        // Valid token: subject lands in extensions.
        let token = sign(&claims(now()), &key);
        let mut req = Request::new(());
        req.metadata_mut()
            .insert("authorization", format!("Bearer {token}").parse().unwrap());
        let out = interceptor(req).unwrap();
        assert_eq!(out.extensions().get::<String>().unwrap(), "player-42");

        // Garbage token rejected even for keepalive.
        let mut req = Request::new(());
        req.metadata_mut()
            .insert("authorization", "Bearer nope".parse().unwrap());
        assert!(interceptor(req).is_err());
    }

    #[test]
    fn require_subject_rejects_when_missing() {
        assert!(require_subject(&Request::new(())).is_err());
        let mut req = Request::new(());
        req.extensions_mut().insert("player-1".to_string());
        assert_eq!(require_subject(&req).unwrap(), "player-1");
    }

    #[test]
    fn dev_mode_inserts_dev_subject() {
        let auth = Auth::default();
        let mut interceptor = auth.interceptor();
        let out = interceptor(Request::new(())).unwrap();
        assert_eq!(out.extensions().get::<String>().unwrap(), "dev");
    }
}
