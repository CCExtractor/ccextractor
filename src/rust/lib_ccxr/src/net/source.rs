use super::{Block, BlockStream, Command, NetError, DEFAULT_TCP_PORT, PING_INTERVAL};
use crate::time::units::Timestamp;
use crate::util::log::{fatal, info, ExitCause};

use socket2::{Domain, Socket, Type};

use std::io;
use std::io::{Read, Write};
use std::net::{
    IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream, ToSocketAddrs,
    UdpSocket,
};

/// An enum of configuration parameters to construct [`RecvSource`].
#[derive(Copy, Clone, Debug)]
pub enum RecvSourceConfig<'a> {
    Tcp {
        /// The port number where TCP socket will be bound.
        ///
        /// If no port number is provided then [`DEFAULT_TCP_PORT`] will be used instead.
        port: Option<u16>,

        /// The password of receiving server.
        ///
        /// The password sent from client will be compared to this and only allow furthur
        /// communication if the passwords match.
        password: Option<&'a str>,
    },
    Udp {
        /// Source's IP address or hostname if trying to open a multicast SSM channel.
        source: Option<&'a str>,

        /// The IP address or hostname where UDP socket will be bound.
        address: Option<&'a str>,

        /// The port number where UDP socket will be bound.
        port: u16,
    },
}

enum SourceSocket {
    Tcp(TcpStream),
    Udp {
        socket: UdpSocket,
        source: Option<Ipv4Addr>,
        address: Ipv4Addr,
    },
}

/// A struct used for receiving subtitle data from the network.
///
/// Even though it exposes methods from [`BlockStream`], it is recommended to not use them.
/// Instead use the methods provided directly by [`RecvSource`] like
/// [`RecvSource::recv_header_or_cc`].
///
/// Note: To create a [`RecvSource`], one must first construct a [`RecvSourceConfig`].
///
/// ```no_run
/// # use lib_ccxr::net::{RecvSource, RecvSourceConfig};
/// let config = RecvSourceConfig::Tcp {
///     port: None,
///     password: Some("12345678"),
/// };
/// let mut recv_source = RecvSource::new(config);
///
/// // Once recv_source is constructed, we can use it to receive data.
/// let block = recv_source.recv_header_or_cc().unwrap();
/// ```
pub struct RecvSource {
    socket: SourceSocket,
    last_ping: Timestamp,
}

impl BlockStream for RecvSource {
    fn send(&mut self, buf: &[u8]) -> io::Result<usize> {
        match &mut self.socket {
            SourceSocket::Tcp(stream) => stream.write(buf),
            SourceSocket::Udp { socket, .. } => socket.send(buf),
        }
    }

    fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match &mut self.socket {
            SourceSocket::Tcp(stream) => stream.read(buf),
            SourceSocket::Udp {
                socket,
                source,
                address,
            } => {
                if cfg!(target_os = "windows") {
                    socket.recv(buf)
                } else {
                    let should_check_source = address.is_multicast() && source.is_some();
                    if should_check_source {
                        loop {
                            if let Ok((size, src_addr)) = socket.recv_from(buf) {
                                if src_addr.ip() == source.unwrap() {
                                    return Ok(size);
                                }
                            }
                        }
                    } else {
                        socket.recv(buf)
                    }
                }
            }
        }
    }
}

impl RecvSource {
    /// Create a new [`RecvSource`] from the configuration parameters of [`RecvSourceConfig`].
    ///
    /// Note: This method attempts to create a server. It does not return a [`Result`]. When
    /// it is unable to start a server, it crashes instantly by calling [`fatal!`].
    ///
    /// This method will continously block until a connection with a client is made.
    pub fn new(config: RecvSourceConfig) -> RecvSource {
        match config {
            RecvSourceConfig::Tcp { port, password } => {
                let port = port.unwrap_or(DEFAULT_TCP_PORT);

                info!(
                    "\n\r----------------------------------------------------------------------\n"
                );
                info!("Binding to {}\n", port);

                let listener = bind_tcp_listener(port).unwrap_or_else(
                    |_| fatal!(cause = ExitCause::Failure; "Unable to start server\n"),
                );

                if let Some(pwd) = &password {
                    info!("Password: {}\n", pwd);
                }

                info!("Waiting for connections\n");

                loop {
                    if let Ok((socket, _)) = listener.accept() {
                        let mut source = RecvSource {
                            socket: SourceSocket::Tcp(socket),
                            last_ping: Timestamp::from_millis(0),
                        };
                        if check_password(&mut source, password) {
                            return source;
                        }

                        info!("Connection closed\n");
                        drop(source);
                    }
                }
            }
            RecvSourceConfig::Udp {
                source,
                address,
                port,
            } => {
                // Handle address resolution - match C behavior more closely
                let address = address.map(|x| {
                    // First try to parse as direct IP address
                    if let Ok(ip) = x.parse::<Ipv4Addr>() {
                        return ip;
                    }

                    // Handle localhost specifically 
                    if x == "localhost" {
                        return Ipv4Addr::LOCALHOST;
                    }

                    // Try DNS resolution with more lenient approach
                    match (x, 0).to_socket_addrs() {
                        Ok(addrs) => {
                            for s in addrs {
                                match s {
                                    SocketAddr::V4(sv4) => return *sv4.ip(),
                                    SocketAddr::V6(sv6) => {
                                        // Convert IPv6 localhost to IPv4
                                        if sv6.ip().is_loopback() {
                                            return Ipv4Addr::LOCALHOST;
                                        }
                                        // Try IPv4-mapped IPv6
                                        if let Some(ipv4) = sv6.ip().to_ipv4_mapped() {
                                            return ipv4;
                                        }
                                    }
                                }
                            }
                            // If we get here, no suitable address was found
                            fatal!(cause = ExitCause::Failure; "Could not resolve udp address to IPv4")
                        },
                        Err(_) => {
                            fatal!(cause = ExitCause::Failure; "Could not resolve udp address")
                        }
                    }
                }).unwrap_or(Ipv4Addr::UNSPECIFIED);

                // Handle source resolution - don't try to resolve hostnames with ports
                let source = source.map(|x| {
                    // Check if this looks like hostname:port format (which is invalid for source)
                    if x.contains(':') {
                        info!(
                            "Warning: Source '{}' contains port - this should be hostname only\n",
                            x
                        );
                        // Try to extract just the hostname part
                        if let Some(hostname) = x.split(':').next() {
                            info!("Extracting hostname '{}' from '{}'\n", hostname, x);
                            return resolve_hostname_to_ipv4(hostname);
                        }
                    }

                    resolve_hostname_to_ipv4(x)
                });

                // Helper function to resolve hostname to IPv4
                fn resolve_hostname_to_ipv4(hostname: &str) -> Ipv4Addr {
                    // First try to parse as direct IP address
                    if let Ok(ip) = hostname.parse::<Ipv4Addr>() {
                        info!("Source address: {}\n", ip);
                        return ip;
                    }

                    // Handle localhost specifically
                    if hostname == "localhost" {
                        info!("Source address: {}\n", Ipv4Addr::LOCALHOST);
                        return Ipv4Addr::LOCALHOST;
                    }

                    // Try DNS resolution
                    match (hostname, 0).to_socket_addrs() {
                        Ok(addrs) => {
                            for s in addrs {
                                info!("Resolved address: {}\n", s);
                                match s {
                                    SocketAddr::V4(sv4) => {
                                        info!("Source address: {}\n", sv4.ip());
                                        return *sv4.ip();
                                    }
                                    SocketAddr::V6(sv6) => {
                                        // Convert IPv6 localhost to IPv4
                                        if sv6.ip().is_loopback() {
                                            info!(
                                                "Source address: {} (converted from IPv6)\n",
                                                Ipv4Addr::LOCALHOST
                                            );
                                            return Ipv4Addr::LOCALHOST;
                                        }
                                        // Try IPv4-mapped IPv6
                                        if let Some(ipv4) = sv6.ip().to_ipv4_mapped() {
                                            info!(
                                                "Source address: {} (converted from IPv6)\n",
                                                ipv4
                                            );
                                            return ipv4;
                                        }
                                    }
                                }
                            }
                            // If we get here, no suitable address was found
                            info!(
                                "Warning: Only IPv6 addresses found for {}, but IPv4 required\n",
                                hostname
                            );
                            fatal!(cause = ExitCause::Failure; "Could not resolve udp source to IPv4")
                        }
                        Err(e) => {
                            info!("DNS resolution failed for {}: {}\n", hostname, e);
                            fatal!(cause = ExitCause::Failure; "Could not resolve udp source")
                        }
                    }
                }

                info!(
                    "Source: {}\n",
                    source
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| "None".to_string())
                );
                info!("Source port: {}\n", port);

                let socket = Socket::new(Domain::IPV4, Type::DGRAM, None).unwrap_or_else(
                    |_| fatal!(cause = ExitCause::Failure; "Socket creation error"),
                );

                if address.is_multicast() {
                    socket.set_reuse_address(true).unwrap_or_else(|_| {
                        info!("Cannot set reuse address\n");
                    });
                }

                let binding_address = if cfg!(target_os = "windows") && address.is_multicast() {
                    Ipv4Addr::UNSPECIFIED
                } else {
                    address
                };

                socket
                    .bind(&SocketAddrV4::new(binding_address, port).into())
                    .unwrap_or_else(|_| fatal!(cause = ExitCause::Bug; "Socket bind error"));

                if address.is_multicast() {
                    if let Some(src) = source {
                        socket.join_ssm_v4(&src, &address, &Ipv4Addr::UNSPECIFIED)
                    } else {
                        socket.join_multicast_v4(&address, &Ipv4Addr::UNSPECIFIED)
                    }
                    .unwrap_or_else(
                        |_| fatal!(cause = ExitCause::Bug; "Cannot join multicast group"),
                    );
                }

                info!(
                    "\n\r----------------------------------------------------------------------\n"
                );
                if address == Ipv4Addr::UNSPECIFIED {
                    info!("\rReading from UDP socket {}\n", port);
                } else if let Some(src) = source {
                    info!("\rReading from UDP socket {}@{}:{}\n", src, address, port);
                } else {
                    info!("\rReading from UDP socket {}:{}\n", address, port);
                }

                RecvSource {
                    socket: SourceSocket::Udp {
                        socket: socket.into(),
                        address,
                        source,
                    },
                    last_ping: Timestamp::from_millis(0),
                }
            }
        }
    }

    /// Receive a [`BinHeader`] or [`BinData`] [`Block`].
    ///
    /// Note that this method will continously block until it receives a
    /// [`BinHeader`] or [`BinData`] [`Block`].
    ///
    /// It returns a [`NetError`] if some transmission failure ocurred or byte format is violated.
    /// It will return a [`None`] if the connection has shutdown down correctly.
    ///
    /// [`BinHeader`]: Command::BinHeader
    /// [`BinData`]: Command::BinData
    pub fn recv_header_or_cc<'a>(&mut self) -> Result<Option<Block<'a>>, NetError> {
        let now = Timestamp::now();
        if self.last_ping.millis() == 0 {
            self.last_ping = now;
        }

        if now - self.last_ping > PING_INTERVAL {
            self.last_ping = now;
            if self.send_ping().is_err() {
                fatal!(cause = ExitCause::Failure; "Unable to send keep-alive packet to client\n");
            }
        }

        loop {
            if let Some(block) = self.recv_block()? {
                if block.command() == Command::BinHeader || block.command() == Command::BinData {
                    return Ok(Some(block));
                }
            } else {
                return Ok(None);
            }
        }
    }

    /// Send a [`Ping`](Command::Ping) [`Block`].
    ///
    /// It returns a [`NetError`] if some transmission failure ocurred, or else it will return a bool
    /// that indicates the status of this connection. It will be `false` if the connection shutdown
    /// correctly.
    fn send_ping(&mut self) -> Result<bool, NetError> {
        self.send_block(&Block::ping())
    }
}

/// Listen on `port` for both IPv6 and IPv4 clients, or only IPv4 if IPv6 is not available.
///
/// Windows makes IPv6 sockets IPv6-only by default, so that has to be turned off before binding.
fn bind_tcp_listener(port: u16) -> io::Result<TcpListener> {
    let dual_stack = || -> io::Result<TcpListener> {
        let socket = Socket::new(Domain::IPV6, Type::STREAM, None)?;
        socket.set_only_v6(false)?;
        // Same as `TcpListener::bind()`, which doesn't set it on Windows
        #[cfg(not(windows))]
        socket.set_reuse_address(true)?;
        socket.bind(&SocketAddr::new(IpAddr::V6(Ipv6Addr::UNSPECIFIED), port).into())?;
        socket.listen(128)?;
        Ok(socket.into())
    };
    dual_stack().or_else(|_| TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)))
}

/// Check if the received password matches with the current password.
///
/// This methods attempts to read a [`Password`](Command::Password) [`Block`] from `socket`. Any
/// form of error in this operation results in `false`.
///
/// If `password` is [`None`], then no checking is done and results in `true`.
fn check_password(socket: &mut RecvSource, password: Option<&str>) -> bool {
    let block = match socket.recv_block() {
        Ok(Some(b)) => b,
        _ => return false,
    };

    let pwd = match password {
        Some(p) => p,
        None => return true,
    };

    if block.command() == Command::Password && String::from_utf8_lossy(block.data()) == *pwd {
        true
    } else {
        #[cfg(feature = "debug_out")]
        {
            eprintln!("[C] Wrong password");
            eprintln!("[S] PASSWORD");
        }
        // TODO: Check if the below portion is really required, since the receiver is not even
        // listening for a Password block
        let _ = socket.send_block(&Block::password(""));

        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tcp_listener_accepts_ipv4() {
        let listener = bind_tcp_listener(0).unwrap();
        let port = listener.local_addr().unwrap().port();

        TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        assert!(listener.accept().is_ok());
    }

    #[test]
    fn test_tcp_listener_accepts_ipv6() {
        let listener = bind_tcp_listener(0).unwrap();
        let addr = listener.local_addr().unwrap();

        // Without IPv6 on this machine, the listener falls back to IPv4
        if addr.is_ipv6() {
            TcpStream::connect((Ipv6Addr::LOCALHOST, addr.port())).unwrap();
            assert!(listener.accept().is_ok());
        }
    }
}
