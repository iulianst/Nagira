//! Downloads from the web.

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub use desktop::download;

/// The bytes at `address`, which is `http` or `https`. Stops with an error once `is_wanted` says no.
///
/// # Errors
///
/// Fails when the server cannot be reached or does not have it, when it takes too long, and when there are more than
/// `max_bytes`. On a phone it always fails: there is nothing yet to download with.
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn download(
    _address: &str,
    _max_bytes: u64,
    _is_wanted: &dyn Fn() -> bool,
) -> std::io::Result<Vec<u8>> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod desktop {
    use std::io::{self, Read};
    use std::sync::{Arc, OnceLock};
    use std::time::Duration;

    use ureq::Agent;
    use ureq::tls::{RootCerts, TlsConfig};

    const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
    const TIMEOUT: Duration = Duration::from_secs(30);
    const REDIRECTS: u32 = 5;
    /// How much is read before asking again whether it is wanted.
    const CHUNK: usize = 64 * 1024;
    /// Some servers refuse a request without a name. This one does not tell which app the reader has.
    const USER_AGENT: &str = "Mozilla/5.0 (compatible)";

    /// The bytes at `address`, which is `http` or `https`. Stops with an error once `is_wanted` says no.
    ///
    /// # Errors
    ///
    /// Fails when the server cannot be reached or does not have it, when it takes too long, and when there are more
    /// than `max_bytes`.
    pub fn download(
        address: &str,
        max_bytes: u64,
        is_wanted: &dyn Fn() -> bool,
    ) -> io::Result<Vec<u8>> {
        let mut response = agent().get(address).call().map_err(ureq::Error::into_io)?;
        let mut body = response.body_mut().as_reader();
        let mut bytes = Vec::new();
        let mut chunk = vec![0; CHUNK];
        loop {
            if !is_wanted() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let count = body.read(&mut chunk)?;
            if count == 0 {
                return Ok(bytes);
            }
            bytes.extend_from_slice(&chunk[..count]);
            if bytes.len() as u64 > max_bytes {
                return Err(io::ErrorKind::FileTooLarge.into());
            }
        }
    }

    /// What makes the requests, shared so that images of one server share a connection.
    fn agent() -> &'static Agent {
        static AGENT: OnceLock<Agent> = OnceLock::new();
        AGENT.get_or_init(|| {
            let tls = TlsConfig::builder()
                .root_certs(RootCerts::PlatformVerifier)
                .unversioned_rustls_crypto_provider(Arc::new(
                    rustls::crypto::aws_lc_rs::default_provider(),
                ))
                .build();
            Agent::config_builder()
                .tls_config(tls)
                .timeout_connect(Some(CONNECT_TIMEOUT))
                .timeout_global(Some(TIMEOUT))
                .max_redirects(REDIRECTS)
                .user_agent(USER_AGENT)
                .accept("image/*")
                .build()
                .into()
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;
        use std::thread;

        /// Answers each request with the next of `answers`. Returns the address, and the requests once all are answered.
        fn server(answers: Vec<String>) -> (String, thread::JoinHandle<Vec<String>>) {
            let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
            let address = format!("http://{}", listener.local_addr().expect("an address"));
            let requests = thread::spawn(move || {
                let answer = |answer: String| {
                    let (mut stream, _) = listener.accept().expect("a request");
                    let lines = BufReader::new(&stream).lines().map_while(Result::ok);
                    let request: Vec<String> = lines.take_while(|line| !line.is_empty()).collect();
                    // A client that has read enough may be gone.
                    let _ = stream.write_all(answer.as_bytes());
                    request.join("\n")
                };
                answers.into_iter().map(answer).collect()
            });
            (address, requests)
        }

        fn ok(body: &str) -> String {
            let length = body.len();
            format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
            )
        }

        #[test]
        fn it_gets_the_bytes_and_says_little() {
            let (address, requests) = server(vec![ok("12345")]);
            let bytes = download(&format!("{address}/a.png?x=1"), 5, &|| true);
            assert_eq!(bytes.expect("it is there"), b"12345");
            let request = requests
                .join()
                .expect("the request")
                .remove(0)
                .to_lowercase();
            assert!(request.starts_with("get /a.png?x=1 "), "{request}");
            for private in ["cookie", "referer", "nagira", "ureq"] {
                assert!(!request.contains(private), "{request}");
            }
        }

        #[test]
        fn it_follows_a_redirect() {
            let moved = "HTTP/1.1 302 Found\r\nLocation: /b\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            let (address, requests) = server(vec![moved.to_owned(), ok("b")]);
            assert_eq!(download(&address, 5, &|| true).expect("it is there"), b"b");
            assert!(requests.join().expect("the requests")[1].starts_with("GET /b "));
        }

        #[test]
        fn it_stops_at_the_limit_and_when_not_wanted() {
            let (address, _requests) = server(vec![ok("123456"), ok("1")]);
            let error = download(&address, 5, &|| true).expect_err("too much");
            assert_eq!(error.kind(), io::ErrorKind::FileTooLarge);
            let error = download(&address, 5, &|| false).expect_err("not wanted");
            assert_eq!(error.kind(), io::ErrorKind::Interrupted);
        }

        #[test]
        fn what_is_not_there_is_an_error() {
            let missing =
                "HTTP/1.1 404 Not Found\r\nContent-Length: 1\r\nConnection: close\r\n\r\nx";
            let (address, _requests) = server(vec![missing.to_owned()]);
            assert!(download(&address, 5, &|| true).is_err());
            for address in ["https://", "http://a b/", "ftp://127.0.0.1/a", "a.png"] {
                assert!(download(address, 5, &|| true).is_err(), "{address}");
            }
        }
    }
}
