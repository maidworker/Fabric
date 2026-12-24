use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

use super::args::{handle, int, num, size, string, text};
use super::raw::Raw;
use crate::types::HKind;
use crate::value::Value;

pub enum Socket {
    Tcp(TcpStream),
    Listener { listener: TcpListener, pending: Option<TcpStream> },
    Udp { socket: UdpSocket, last: String },
}

fn addresses(host: &str, port: u16) -> Result<Vec<SocketAddr>, String> {
    (host, port)
        .to_socket_addrs()
        .map(|found| found.collect())
        .map_err(|error| format!("wire: cannot resolve `{host}`: {error}"))
}

fn port_of(a: &[Value], index: usize) -> Result<u16, String> {
    let port = int(a, index)?;
    u16::try_from(port).map_err(|_| format!("wire: {port} is not a port number (0 to 65535)"))
}

fn wait_of(a: &[Value], index: usize) -> Result<Option<Duration>, String> {
    let ms = num(a, index)?;
    if ms.is_nan() {
        return Err("wire: the timeout must be a number".into());
    }
    Ok(if ms < 0.0 { None } else { Some(Duration::from_secs_f64((ms / 1000.0).max(0.001))) })
}

fn timed_out(error: &std::io::Error) -> bool {
    matches!(error.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut)
}

fn ready_listener(listener: &TcpListener, pending: &mut Option<TcpStream>, wait: Option<Duration>) -> Result<bool, String> {
    if pending.is_some() {
        return Ok(true);
    }
    let limit = wait.map(|wait| Instant::now() + wait);
    listener.set_nonblocking(wait.is_some()).map_err(|error| format!("wire: {error}"))?;
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false).map_err(|error| format!("wire: {error}"))?;
                *pending = Some(stream);
                listener.set_nonblocking(false).map_err(|error| format!("wire: {error}"))?;
                return Ok(true);
            }
            Err(error) if timed_out(&error) => {
                if limit.is_some_and(|limit| Instant::now() >= limit) {
                    listener.set_nonblocking(false).map_err(|error| format!("wire: {error}"))?;
                    return Ok(false);
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(error) => return Err(format!("wire: accept failed: {error}")),
        }
    }
}

pub fn call(sockets: &mut Vec<Option<Socket>>, raw: &mut Raw, item: &str, a: &[Value]) -> Result<Value, String> {
    let add = |socket: Socket, sockets: &mut Vec<Option<Socket>>| {
        sockets.push(Some(socket));
        Value::Handle(HKind::Socket, (sockets.len() - 1) as u32)
    };
    match item {
        "resolve" => {
            let found = addresses(text(a, 0)?, 0)?;
            found.first().map(|addr| string(addr.ip().to_string())).ok_or_else(|| "wire::resolve: no address found".to_string())
        }
        "resolve_all" => {
            let found = addresses(text(a, 0)?, 0)?;
            Ok(string(found.iter().map(|addr| addr.ip().to_string()).collect::<Vec<_>>().join("\n")))
        }
        "tcp_connect" => {
            let (host, port) = (text(a, 0)?, port_of(a, 1)?);
            let wait = wait_of(a, 2)?;
            let mut last = String::from("no address");
            for addr in addresses(host, port)? {
                let attempt = match wait {
                    Some(wait) => TcpStream::connect_timeout(&addr, wait),
                    None => TcpStream::connect(addr),
                };
                match attempt {
                    Ok(stream) => return Ok(add(Socket::Tcp(stream), sockets)),
                    Err(error) => last = error.to_string(),
                }
            }
            Err(format!("wire::tcp_connect: cannot connect to {host}:{port}: {last}"))
        }
        "tcp_listen" => {
            let listener = TcpListener::bind((text(a, 0)?, port_of(a, 1)?)).map_err(|error| format!("wire::tcp_listen: {error}"))?;
            Ok(add(Socket::Listener { listener, pending: None }, sockets))
        }
        "udp_bind" => {
            let socket = UdpSocket::bind((text(a, 0)?, port_of(a, 1)?)).map_err(|error| format!("wire::udp_bind: {error}"))?;
            Ok(add(Socket::Udp { socket, last: String::new() }, sockets))
        }
        _ => {
            let id = handle(a, 0, HKind::Socket)?;
            if item == "close" {
                let slot = sockets.get_mut(id as usize).filter(|slot| slot.is_some()).ok_or("wire::close: the socket is already closed")?;
                *slot = None;
                return Ok(Value::Nil);
            }
            if item == "accept" {
                let wait = wait_of(a, 1)?;
                let stream = match sockets.get_mut(id as usize).and_then(Option::as_mut) {
                    Some(Socket::Listener { listener, pending }) => {
                        if !ready_listener(listener, pending, wait)? {
                            return Err("wire::accept: timed out".into());
                        }
                        pending.take()
                    }
                    Some(_) => return Err("wire::accept: the socket is not a listener".into()),
                    None => return Err("wire: the socket is closed".into()),
                };
                return Ok(add(Socket::Tcp(stream.ok_or("wire::accept: nothing to accept")?), sockets));
            }
            let socket = sockets.get_mut(id as usize).and_then(Option::as_mut).ok_or("wire: the socket is closed")?;
            operate(socket, raw, item, a)
        }
    }
}

fn operate(socket: &mut Socket, raw: &mut Raw, item: &str, a: &[Value]) -> Result<Value, String> {
    let io = |error: std::io::Error| format!("wire::{item}: {error}");
    match item {
        "local_port" => {
            let addr = match socket {
                Socket::Tcp(stream) => stream.local_addr(),
                Socket::Listener { listener, .. } => listener.local_addr(),
                Socket::Udp { socket, .. } => socket.local_addr(),
            };
            Ok(Value::Num(f64::from(addr.map_err(io)?.port())))
        }
        "wait_readable" => {
            let wait = wait_of(a, 1)?;
            match socket {
                Socket::Listener { listener, pending } => ready_listener(listener, pending, wait.or(None)).map(Value::Bool),
                Socket::Tcp(stream) => {
                    stream.set_read_timeout(wait).map_err(io)?;
                    let mut probe = [0u8; 1];
                    match stream.peek(&mut probe) {
                        Ok(_) => Ok(Value::Bool(true)),
                        Err(error) if timed_out(&error) => Ok(Value::Bool(false)),
                        Err(error) => Err(io(error)),
                    }
                }
                Socket::Udp { socket, .. } => {
                    socket.set_read_timeout(wait).map_err(io)?;
                    let mut probe = [0u8; 1];
                    match socket.peek_from(&mut probe) {
                        Ok(_) => Ok(Value::Bool(true)),
                        Err(error) if timed_out(&error) => Ok(Value::Bool(false)),
                        Err(error) => Err(io(error)),
                    }
                }
            }
        }
        "send" | "send_block" => {
            let Socket::Tcp(stream) = socket else { return Err(format!("wire::{item} needs a connected TCP socket")) };
            let bytes: Vec<u8> = if item == "send" {
                text(a, 1)?.as_bytes().to_vec()
            } else {
                raw.range(handle(a, 1, HKind::Block)?, size(a, 2)?, size(a, 3)?)?.to_vec()
            };
            stream.write_all(&bytes).map_err(io)?;
            Ok(Value::Num(bytes.len() as f64))
        }
        "recv" | "recv_block" => {
            let Socket::Tcp(stream) = socket else { return Err(format!("wire::{item} needs a connected TCP socket")) };
            let wait = wait_of(a, if item == "recv" { 2 } else { 4 })?;
            stream.set_read_timeout(wait).map_err(io)?;
            if item == "recv" {
                let mut buffer = vec![0u8; size(a, 1)?.min(1 << 24)];
                match stream.read(&mut buffer) {
                    Ok(count) => Ok(string(String::from_utf8_lossy(&buffer[..count]).into_owned())),
                    Err(error) if timed_out(&error) => Err("wire::recv: timed out".into()),
                    Err(error) => Err(io(error)),
                }
            } else {
                let target = raw.range(handle(a, 1, HKind::Block)?, size(a, 2)?, size(a, 3)?)?;
                match stream.read(target) {
                    Ok(count) => Ok(Value::Num(count as f64)),
                    Err(error) if timed_out(&error) => Err("wire::recv_block: timed out".into()),
                    Err(error) => Err(io(error)),
                }
            }
        }
        "udp_send_to" => {
            let Socket::Udp { socket, .. } = socket else { return Err("wire::udp_send_to needs a UDP socket".into()) };
            let (host, port, payload) = (text(a, 1)?, port_of(a, 2)?, text(a, 3)?);
            let target = addresses(host, port)?.into_iter().next().ok_or("wire::udp_send_to: no address found")?;
            Ok(Value::Num(socket.send_to(payload.as_bytes(), target).map_err(io)? as f64))
        }
        "udp_recv" => {
            let Socket::Udp { socket, last } = socket else { return Err("wire::udp_recv needs a UDP socket".into()) };
            socket.set_read_timeout(wait_of(a, 2)?).map_err(io)?;
            let mut buffer = vec![0u8; size(a, 1)?.min(1 << 16)];
            match socket.recv_from(&mut buffer) {
                Ok((count, from)) => {
                    *last = from.to_string();
                    Ok(string(String::from_utf8_lossy(&buffer[..count]).into_owned()))
                }
                Err(error) if timed_out(&error) => Err("wire::udp_recv: timed out".into()),
                Err(error) => Err(io(error)),
            }
        }
        "last_sender" => match socket {
            Socket::Udp { last, .. } => Ok(string(last.clone())),
            _ => Err("wire::last_sender needs a UDP socket".into()),
        },
        other => Err(format!("unknown native function 'wire::{other}'")),
    }
}
