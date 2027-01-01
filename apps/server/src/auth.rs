use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use jsonwebtoken::{
    Algorithm, DecodingKey, Validation, decode, decode_header,
    jwk::{JwkSet, KeyAlgorithm, KeyOperations, PublicKeyUse},
};
use reqwest::Client;
use sha2::{Digest, Sha256};
use url::Url;
use zeroize::Zeroizing;

#[derive(Clone)]
pub(crate) struct Provider {
    pub issuer: String,
    pub client_id: String,
    authorization: Url,
    token: Url,
    keys: Url,
    client: Client,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Challenge {
    redirect_uri: String,
    code_challenge: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Exchange {
    challenge_id: Uuid,
    code: String,
    verifier: String,
}
#[derive(Deserialize)]
struct Grant {
    id_token: String,
}
#[derive(Deserialize)]
struct Claims {
    sub: String,
    nonce: String,
    exp: i64,
    iat: i64,
    aud: Value,
    azp: Option<String>,
    auth_time: Option<i64>,
}
fn random() -> String {
    let mut bytes = [0u8; 32];
    bytes[..16].copy_from_slice(Uuid::new_v4().as_bytes());
    bytes[16..].copy_from_slice(Uuid::new_v4().as_bytes());
    URL_SAFE_NO_PAD.encode(bytes)
}
fn endpoint(s: &str, loopback: bool) -> Result<Url> {
    let u = Url::parse(s).map_err(|_| bad("invalid_provider"))?;
    let local = loopback && u.scheme() == "http" && u.host_str() == Some("127.0.0.1");
    if (!local && u.scheme() != "https")
        || u.host_str().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
        || u.fragment().is_some()
        || u.query().is_some()
    {
        return Err(bad("invalid_provider"));
    }
    Ok(u)
}
async fn read_json<T: DeserializeOwned>(mut response: reqwest::Response) -> Result<T> {
    if !response.status().is_success() {
        return Err(unauthorized());
    }
    let mut bytes = Zeroizing::new(vec![]);
    while let Some(chunk) = response.chunk().await.map_err(|_| unavailable())? {
        if bytes.len() + chunk.len() > 262144 {
            return Err(unauthorized());
        }
        bytes.extend_from_slice(&chunk)
    }
    serde_json::from_slice(&bytes).map_err(|_| unauthorized())
}
impl Provider {
    pub(crate) fn read() -> Result<Self> {
        let local = env::var("ARGUS_ALLOW_LOOPBACK_OIDC").as_deref() == Ok("1");
        if local && !bind()?.ip().is_loopback() {
            return Err(bad("invalid_provider"));
        }
        let issuer = required("ARGUS_OIDC_ISSUER")?;
        endpoint(&issuer, local)?;
        let client_id = required("ARGUS_OIDC_CLIENT_ID")?;
        if !valid_id(&client_id) {
            return Err(bad("invalid_provider"));
        }
        Ok(Self {
            issuer,
            client_id,
            authorization: endpoint(&required("ARGUS_OIDC_AUTHORIZATION")?, local)?,
            token: endpoint(&required("ARGUS_OIDC_TOKEN")?, local)?,
            keys: endpoint(&required("ARGUS_OIDC_JWKS")?, local)?,
            client: Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .no_proxy()
                .timeout(Duration::from_secs(12))
                .build()
                .map_err(|_| unavailable())?,
        })
    }
    async fn redeem(&self, input: Exchange, nonce: &str, callback: &str) -> Result<Claims> {
        let verifier = Zeroizing::new(input.verifier);
        let code = Zeroizing::new(input.code);
        let grant: Grant = read_json(
            self.client
                .post(self.token.clone())
                .form(&[
                    ("grant_type", "authorization_code"),
                    ("client_id", self.client_id.as_str()),
                    ("code", code.as_str()),
                    ("redirect_uri", callback),
                    ("code_verifier", verifier.as_str()),
                ])
                .send()
                .await
                .map_err(|_| unavailable())?,
        )
        .await?;
        let token = Zeroizing::new(grant.id_token);
        let header = decode_header(&token).map_err(|_| unauthorized())?;
        if header.alg != Algorithm::RS256 {
            return Err(unauthorized());
        }
        let kid = header
            .kid
            .filter(|x| valid_id(x))
            .ok_or_else(unauthorized)?;
        // Only the configured JWKS endpoint supplies keys. Never honor a URL in the token.
        let set: JwkSet = read_json(
            self.client
                .get(self.keys.clone())
                .send()
                .await
                .map_err(|_| unavailable())?,
        )
        .await?;
        let key = set.find(&kid).ok_or_else(unauthorized)?;
        if key
            .common
            .key_algorithm
            .is_some_and(|a| a != KeyAlgorithm::RS256)
            || key
                .common
                .public_key_use
                .as_ref()
                .is_some_and(|u| *u != PublicKeyUse::Signature)
            || key
                .common
                .key_operations
                .as_ref()
                .is_some_and(|ops| !ops.contains(&KeyOperations::Verify))
        {
            return Err(unauthorized());
        }
        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_audience(&[&self.client_id]);
        validation.set_issuer(&[&self.issuer]);
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        validation.validate_nbf = true;
        validation.leeway = 0;
        let decoding = DecodingKey::from_jwk(key).map_err(|_| unauthorized())?;
        let claims = decode::<Claims>(&token, &decoding, &validation)
            .map_err(|_| unauthorized())?
            .claims;
        let t = Utc::now().timestamp();
        let multi = claims.aud.as_array().is_some_and(|a| a.len() > 1);
        if !valid_subject(&claims.sub)
            || claims.nonce != nonce
            || claims.exp <= t
            || claims.iat > t + 30
            || claims.iat < t - 300
            || claims.auth_time.is_some_and(|v| v > t + 30 || v < t - 900)
            || (multi && claims.azp.is_none())
            || claims.azp.as_ref().is_some_and(|v| v != &self.client_id)
        {
            return Err(unauthorized());
        }
        Ok(claims)
    }
}

impl App {
    pub(crate) async fn challenge(&self, request: &str, body: Value) -> Result<Value> {
        let input: Challenge = parse(body)?;
        let uri = endpoint(&input.redirect_uri, true).map_err(|_| bad("invalid_callback"))?;
        if uri.scheme() != "http"
            || uri.host_str() != Some("127.0.0.1")
            || uri.port().is_none_or(|p| p < 1024)
            || uri.path() != "/callback"
            || uri.as_str() != input.redirect_uri
            || input.code_challenge.len() != 43
            || !URL_SAFE_NO_PAD
                .decode(&input.code_challenge)
                .is_ok_and(|s| s.len() == 32)
        {
            return Err(bad("invalid_callback"));
        }
        let mut db = self.pool.get().await?;
        let tx = db.transaction().await?;
        tx.batch_execute("DELETE FROM argus_challenge WHERE expires_at<=now(); DELETE FROM argus_session WHERE expires_at<=now();").await?;
        let count: i64 = tx
            .query_one("SELECT count(*) FROM argus_challenge", &[])
            .await?
            .get(0);
        if count >= 1024 {
            return Err(fault(429, "rate_limited"));
        }
        let row=tx.query_one("INSERT INTO argus_challenge(id,request,nonce,state,pkce,callback,expires_at) VALUES($1,$2,$3,$4,$5,$6,now()+interval '3 minutes')
            ON CONFLICT(request) DO UPDATE SET request=excluded.request RETURNING id,nonce,state,pkce,callback",
            &[&Uuid::new_v4(),&request,&random(),&random(),&input.code_challenge,&input.redirect_uri]).await?;
        if row.get::<_, String>(3) != input.code_challenge
            || row.get::<_, String>(4) != input.redirect_uri
        {
            return Err(conflict("request_conflict"));
        }
        let id: Uuid = row.get(0);
        let state: String = row.get(2);
        let mut url = self.auth.authorization.clone();
        url.query_pairs_mut().extend_pairs([
            ("client_id", self.auth.client_id.as_str()),
            ("response_type", "code"),
            ("scope", "openid"),
            ("redirect_uri", &input.redirect_uri),
            ("nonce", row.get::<_, &str>(1)),
            ("state", &state),
            ("code_challenge", &input.code_challenge),
            ("code_challenge_method", "S256"),
            ("max_age", "900"),
        ]);
        tx.commit().await?;
        Ok(
            json!({"challenge_id":id,"authorization_url":url.as_str(),"state":state,"issuer":self.auth.issuer}),
        )
    }
    pub(crate) async fn login(&self, body: Value) -> Result<Value> {
        let input: Exchange = parse(body)?;
        if !(43..=128).contains(&input.verifier.len())
            || !input
                .verifier
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-._~".contains(&c))
            || input.code.len() > 8192
            || input.code.is_empty()
        {
            return Err(unauthorized());
        }
        let pkce = URL_SAFE_NO_PAD.encode(Sha256::digest(input.verifier.as_bytes()));
        let row=self.pool.get().await?.query_opt("DELETE FROM argus_challenge WHERE id=$1 AND pkce=$2 AND expires_at>now() RETURNING nonce,callback",
            &[&input.challenge_id,&pkce]).await?.ok_or_else(unauthorized)?;
        let validated = self.auth.redeem(input, row.get(0), row.get(1)).await;
        let mut db = self.pool.get().await?;
        let tx = db.transaction().await?;
        let claims = match validated {
            Ok(c) => c,
            Err(problem) => {
                audit(&tx, None, "", "login", "session", problem.reason()).await?;
                tx.commit().await?;
                return Err(problem);
            }
        };
        let subject = claims.sub;
        let granted = tx
            .query_one(
                "SELECT EXISTS(SELECT 1 FROM argus_member WHERE subject=$1 AND active)",
                &[&subject],
            )
            .await?
            .get::<_, bool>(0);
        if !granted {
            audit(&tx, None, &subject, "login", "session", "access_denied").await?;
            tx.commit().await?;
            return Err(denied());
        }
        let token = Zeroizing::new(random());
        let expires = DateTime::from_timestamp(claims.exp.min(Utc::now().timestamp() + 3600), 0)
            .ok_or_else(unauthorized)?;
        tx.execute(
            "INSERT INTO argus_session(digest,subject,expires_at) VALUES($1,$2,$3)",
            &[&hash(token.as_bytes()), &subject, &expires],
        )
        .await?;
        audit_login(&tx, &subject, "login", "ok").await?;
        tx.commit().await?;
        Ok(json!({"subject":subject,"expires_at":expires,"token":token.as_str()}))
    }
}
pub(crate) async fn current(tx: &Tx<'_>, digest: &str, writing: bool) -> Result<String> {
    let sql = if writing {
        "SELECT subject FROM argus_session WHERE digest=$1 AND NOT revoked AND expires_at>clock_timestamp() FOR UPDATE"
    } else {
        "SELECT subject FROM argus_session WHERE digest=$1 AND NOT revoked AND expires_at>clock_timestamp() FOR SHARE"
    };
    Ok(tx
        .query_opt(sql, &[&digest])
        .await?
        .ok_or_else(unauthorized)?
        .get(0))
}
