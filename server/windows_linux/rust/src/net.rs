use socket2::{Domain, Protocol, SockRef, Socket, Type};
use std::io;
use std::net::{SocketAddr, TcpListener, TcpStream};

/// SO_REUSEADDR + bind 0.0.0.0:port + listen(backlog)
pub fn listen(port: u16, backlog: i32) -> io::Result<TcpListener> {
    let s = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP))?;
    s.set_reuse_address(true)?;
    let addr: SocketAddr = ([0, 0, 0, 0], port).into();
    s.bind(&addr.into())?;
    s.listen(backlog)?;
    Ok(s.into())
}

pub fn tune(stream: &TcpStream, keepalive: bool, send_buf: Option<usize>) {
    let _ = stream.set_nodelay(true);
    let r = SockRef::from(stream);
    if keepalive {
        let _ = r.set_keepalive(true);
    }
    if let Some(n) = send_buf {
        let _ = r.set_send_buffer_size(n);
    }
}

pub fn udp_loopback(recv_buf: usize) -> io::Result<std::net::UdpSocket> {
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    let _ = s.set_recv_buffer_size(recv_buf);
    let addr: SocketAddr = ([127, 0, 0, 1], 0).into();
    s.bind(&addr.into())?;
    Ok(s.into())
}

pub fn is_timeout(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut)
}
