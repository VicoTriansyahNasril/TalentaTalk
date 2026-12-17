//! AWS Signature Version 4 for S3 requests (header-based, single chunk, signed payload hash).
//! Only what `S3Store` needs: path-style URLs, no query parameters, three signed headers
//! (`host`, `x-amz-content-sha256`, `x-amz-date`). Correctness against a real server is checked
//! by the E2E run against RustFS; the unit tests pin the canonical forms.

use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};

pub const ALGORITHM: &str = "AWS4-HMAC-SHA256";
pub const SIGNED_HEADERS: &str = "host;x-amz-content-sha256;x-amz-date";

pub struct Credentials<'a> {
    pub access_key: &'a str,
    pub secret_key: &'a str,
    pub region: &'a str,
}

/// What gets signed for one request.
pub struct Request<'a> {
    pub method: &'a str,
    /// Raw (unencoded) path, e.g. `/bucket/audio/x.wav`.
    pub path: &'a str,
    /// `host` or `host:port` exactly as sent.
    pub host: &'a str,
    /// `YYYYMMDD'T'HHMMSS'Z'`.
    pub amz_date: &'a str,
    pub payload_sha256: &'a str,
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

fn hmac(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(key).expect("HMAC accepts any key length");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

/// RFC 3986 encoding as S3 expects it: unreserved characters stay, `/` stays in paths.
pub fn uri_encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn canonical_request(req: &Request<'_>) -> String {
    format!(
        "{method}\n{path}\n\nhost:{host}\nx-amz-content-sha256:{payload}\nx-amz-date:{date}\n\n{SIGNED_HEADERS}\n{payload}",
        method = req.method,
        path = uri_encode_path(req.path),
        host = req.host,
        payload = req.payload_sha256,
        date = req.amz_date,
    )
}

pub fn scope(amz_date: &str, region: &str) -> String {
    format!("{}/{region}/s3/aws4_request", &amz_date[..8])
}

pub fn string_to_sign(req: &Request<'_>, region: &str) -> String {
    format!(
        "{ALGORITHM}\n{}\n{}\n{}",
        req.amz_date,
        scope(req.amz_date, region),
        sha256_hex(canonical_request(req).as_bytes())
    )
}

pub fn signing_key(secret_key: &str, date: &str, region: &str) -> Vec<u8> {
    let k_date = hmac(format!("AWS4{secret_key}").as_bytes(), date.as_bytes());
    let k_region = hmac(&k_date, region.as_bytes());
    let k_service = hmac(&k_region, b"s3");
    hmac(&k_service, b"aws4_request")
}

/// The `Authorization` header value.
pub fn authorization(req: &Request<'_>, creds: &Credentials<'_>) -> String {
    let key = signing_key(creds.secret_key, &req.amz_date[..8], creds.region);
    let signature = hex(&hmac(&key, string_to_sign(req, creds.region).as_bytes()));
    format!(
        "{ALGORITHM} Credential={}/{}, SignedHeaders={SIGNED_HEADERS}, Signature={signature}",
        creds.access_key,
        scope(req.amz_date, creds.region)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    fn req() -> Request<'static> {
        Request {
            method: "PUT",
            path: "/talentatalk-audio/audio/pronunciation/a b+c.wav",
            host: "localhost:9200",
            amz_date: "20261217T080000Z",
            payload_sha256: EMPTY_SHA256,
        }
    }

    #[test]
    fn empty_payload_hash() {
        assert_eq!(sha256_hex(b""), EMPTY_SHA256);
    }

    #[test]
    fn path_encoding_keeps_slashes_and_unreserved() {
        assert_eq!(uri_encode_path("/b/a-z_0.9~/x y+z"), "/b/a-z_0.9~/x%20y%2Bz");
    }

    #[test]
    fn canonical_request_layout() {
        assert_eq!(
            canonical_request(&req()),
            format!(
                "PUT\n/talentatalk-audio/audio/pronunciation/a%20b%2Bc.wav\n\nhost:localhost:9200\n\
                 x-amz-content-sha256:{EMPTY_SHA256}\nx-amz-date:20261217T080000Z\n\n\
                 host;x-amz-content-sha256;x-amz-date\n{EMPTY_SHA256}"
            )
        );
    }

    #[test]
    fn string_to_sign_layout() {
        let sts = string_to_sign(&req(), "us-east-1");
        let lines: Vec<&str> = sts.lines().collect();
        assert_eq!(lines[0], ALGORITHM);
        assert_eq!(lines[1], "20261217T080000Z");
        assert_eq!(lines[2], "20261217/us-east-1/s3/aws4_request");
        assert_eq!(lines[3], sha256_hex(canonical_request(&req()).as_bytes()));
    }

    #[test]
    fn authorization_header_shape_and_determinism() {
        let creds = Credentials {
            access_key: "change-me",
            secret_key: "change-me",
            region: "us-east-1",
        };
        let a = authorization(&req(), &creds);
        assert_eq!(a, authorization(&req(), &creds));
        assert!(a.starts_with(
            "AWS4-HMAC-SHA256 Credential=change-me/20261217/us-east-1/s3/aws4_request, \
             SignedHeaders=host;x-amz-content-sha256;x-amz-date, Signature="
        ));
        let sig = a.rsplit('=').next().unwrap();
        assert_eq!(sig.len(), 64);
        let other = Credentials {
            secret_key: "change-me-too",
            ..creds
        };
        assert_ne!(a, authorization(&req(), &other));
    }

    #[test]
    fn hmac_matches_rfc4231_case_2() {
        // RFC 4231 test case 2 (HMAC-SHA-256, key "Jefe").
        assert_eq!(
            hex(&hmac(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }
}
