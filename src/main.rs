#![forbid(unsafe_code)]
//! sigmaos-api-gateway CLI — route real requests through the gateway.
//!
//! Commands:
//!   request <METHOD> <path> [--header K:V]... [--body STR]
//!   routes                              list registered route patterns
//!
//! Built-in routes: /health, /echo, /routes, /status/*.

use sigmaos_api_gateway::{ApiGateway, GatewayError, Request, Response};
use std::process::ExitCode;

fn health(_: &Request) -> Result<Response, GatewayError> {
    Ok(Response::ok().with_body(b"OK".to_vec()))
}

fn echo(req: &Request) -> Result<Response, GatewayError> {
    let mut body = format!("{} {}\n", req.method, req.path);
    let mut headers: Vec<_> = req.headers.iter().collect();
    headers.sort();
    for (k, v) in headers {
        body.push_str(&format!("{k}: {v}\n"));
    }
    body.push_str(&format!("body_bytes={}", req.body.len()));
    Ok(Response::ok()
        .with_header("content-type", "text/plain")
        .with_body(body.into_bytes()))
}

fn routes(_: &Request) -> Result<Response, GatewayError> {
    Ok(Response::ok().with_body(b"/health\n/echo\n/routes\n/status/*".to_vec()))
}

fn status(req: &Request) -> Result<Response, GatewayError> {
    let code: u16 = req
        .path
        .rsplit('/')
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or(200);
    Ok(Response::new(code).with_body(format!("status {code}").into_bytes()))
}

/// Middleware: reject empty method, stamp X-Request-Id.
fn guard(req: &mut Request) -> Result<(), GatewayError> {
    if req.method.trim().is_empty() {
        return Err(GatewayError::MiddlewareError("empty method".into()));
    }
    req.headers
        .entry("x-request-id".to_string())
        .or_insert_with(|| format!("req-{}", req.path.len()));
    Ok(())
}

fn build_gateway() -> ApiGateway {
    let mut gw = ApiGateway::new();
    gw.add_middleware(guard);
    gw.add_route("/health", health);
    gw.add_route("/echo", echo);
    gw.add_route("/routes", routes);
    gw.add_route("/status/*", status);
    gw
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        eprintln!("usage: sigmaos-api-gateway <request|routes> ...");
        return ExitCode::from(2);
    };
    let mut gw = build_gateway();

    match cmd {
        "routes" => {
            for r in ["/health", "/echo", "/routes", "/status/*"] {
                println!("{r}");
            }
            ExitCode::SUCCESS
        }
        "request" => {
            let (Some(method), Some(path)) = (args.get(1), args.get(2)) else {
                eprintln!("usage: sigmaos-api-gateway request <METHOD> <path> [--header K:V]... [--body STR]");
                return ExitCode::from(2);
            };
            let mut req = Request::new(method.clone(), path.clone());
            let mut i = 3;
            while i < args.len() {
                match args[i].as_str() {
                    "--header" => {
                        i += 1;
                        let Some(h) = args.get(i) else { break };
                        if let Some((k, v)) = h.split_once(':') {
                            req = req.with_header(k.trim(), v.trim());
                        }
                    }
                    "--body" => {
                        i += 1;
                        if let Some(b) = args.get(i) {
                            req = req.with_body(b.clone().into_bytes());
                        }
                    }
                    other => {
                        eprintln!("sigmaos-api-gateway: unexpected arg: {other}");
                        return ExitCode::from(2);
                    }
                }
                i += 1;
            }
            match gw.handle(req) {
                Ok(res) => {
                    println!("HTTP/1.1 {}", res.status);
                    let mut headers: Vec<_> = res.headers.iter().collect();
                    headers.sort();
                    for (k, v) in headers {
                        println!("{k}: {v}");
                    }
                    println!();
                    print!("{}", String::from_utf8_lossy(&res.body));
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("sigmaos-api-gateway: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        other => {
            eprintln!("sigmaos-api-gateway: unknown command: {other}");
            ExitCode::from(2)
        }
    }
}
