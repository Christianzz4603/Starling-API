//! Networking for mods: a packet codec and a router from named channels to typed handlers.
//!
//! A mod defines a packet type, implements [`Packet`] to write and read its fields with
//! [`PacketWriter`] and [`PacketReader`], and registers it on a channel named by an
//! [`Identifier`]. When a payload arrives, [`Network::dispatch`] decodes it, rejects anything
//! malformed or oversized before a handler sees it, and calls the handler with a typed value.
//!
//! The wire format is Minecraft's: big-endian numbers and variable-length integers. This crate
//! does not touch a connection. Carrying payloads over Starling's or Sunrise's custom-payload
//! channel is the adapter's job.

use sapi_core::{BlockPos, Identifier};
use std::fmt;

/// The most a client may send a server in one payload, as Minecraft limits it.
pub const MAX_TO_SERVER: usize = 32_767;
/// The most a server may send a client in one payload, as Minecraft limits it.
pub const MAX_TO_CLIENT: usize = 1_048_576;

/// Which way a packet travels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Client to server.
    ToServer,
    /// Server to client.
    ToClient,
}

impl Direction {
    /// The largest payload allowed in this direction.
    #[must_use]
    pub const fn max_payload(self) -> usize {
        match self {
            Direction::ToServer => MAX_TO_SERVER,
            Direction::ToClient => MAX_TO_CLIENT,
        }
    }
}

/// Why a payload could not be decoded or routed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetworkError {
    /// The payload ended before a field was complete.
    Eof,
    /// A variable-length integer was longer than five bytes or overflowed 32 bits.
    BadVarInt,
    /// A string was not valid UTF-8.
    BadUtf8,
    /// A string or byte array was longer than the reader's limit.
    TooLong {
        /// The length the packet claimed.
        len: usize,
        /// The most that was allowed.
        max: usize,
    },
    /// A field held a value its type does not allow.
    Invalid(String),
    /// Bytes were left after the packet was fully read.
    Trailing(usize),
    /// The payload is larger than its direction allows.
    TooLarge {
        /// The payload's size.
        len: usize,
        /// The direction's limit.
        max: usize,
    },
    /// No handler is registered for this channel and direction.
    UnknownChannel(String),
    /// A handler for this channel and direction is already registered.
    Duplicate(String),
}

impl fmt::Display for NetworkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Eof => f.write_str("payload ended early"),
            Self::BadVarInt => f.write_str("malformed variable-length integer"),
            Self::BadUtf8 => f.write_str("text is not valid UTF-8"),
            Self::TooLong { len, max } => {
                write!(f, "field of {len} bytes exceeds the limit of {max}")
            }
            Self::Invalid(s) => write!(f, "invalid value: {s}"),
            Self::Trailing(n) => write!(f, "{n} unread bytes after the packet"),
            Self::TooLarge { len, max } => {
                write!(f, "payload of {len} bytes exceeds the limit of {max}")
            }
            Self::UnknownChannel(s) => write!(f, "no handler for channel `{s}`"),
            Self::Duplicate(s) => {
                write!(f, "channel `{s}` already has a handler in that direction")
            }
        }
    }
}

impl std::error::Error for NetworkError {}

/// Builds a payload.
#[derive(Clone, Debug, Default)]
pub struct PacketWriter {
    buf: Vec<u8>,
}

impl PacketWriter {
    /// An empty writer.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The bytes written so far.
    #[must_use]
    pub fn finish(self) -> Vec<u8> {
        self.buf
    }

    /// One byte.
    pub fn write_u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    /// A boolean as one byte.
    pub fn write_bool(&mut self, v: bool) {
        self.buf.push(u8::from(v));
    }

    /// A big-endian 32-bit integer.
    pub fn write_i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    /// A big-endian 64-bit integer.
    pub fn write_i64(&mut self, v: i64) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    /// A big-endian 32-bit float.
    pub fn write_f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    /// A big-endian 64-bit float.
    pub fn write_f64(&mut self, v: f64) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    /// A variable-length integer, one to five bytes.
    pub fn write_var_u32(&mut self, mut v: u32) {
        while v >= 0x80 {
            self.buf.push((v & 0x7f) as u8 | 0x80);
            v >>= 7;
        }
        self.buf.push(v as u8);
    }

    /// A length-prefixed byte array.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        self.write_var_u32(bytes.len() as u32);
        self.buf.extend_from_slice(bytes);
    }

    /// A length-prefixed UTF-8 string.
    pub fn write_str(&mut self, text: &str) {
        self.write_bytes(text.as_bytes());
    }

    /// An identifier, as its `namespace:path` string.
    pub fn write_identifier(&mut self, id: &Identifier) {
        self.write_str(id.as_str());
    }

    /// A block position, as three 32-bit integers.
    pub fn write_block_pos(&mut self, pos: BlockPos) {
        self.write_i32(pos.x);
        self.write_i32(pos.y);
        self.write_i32(pos.z);
    }
}

/// Reads a payload, refusing anything that runs past its end or past a stated limit.
#[derive(Clone, Debug)]
pub struct PacketReader<'a> {
    rest: &'a [u8],
}

impl<'a> PacketReader<'a> {
    /// A reader over `payload`.
    #[must_use]
    pub fn new(payload: &'a [u8]) -> Self {
        Self { rest: payload }
    }

    /// How many bytes are left.
    #[must_use]
    pub fn remaining(&self) -> usize {
        self.rest.len()
    }

    /// Fails if any bytes are left, which means the sender and receiver disagree on the format.
    pub fn finish(self) -> Result<(), NetworkError> {
        if self.rest.is_empty() {
            Ok(())
        } else {
            Err(NetworkError::Trailing(self.rest.len()))
        }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], NetworkError> {
        if self.rest.len() < n {
            return Err(NetworkError::Eof);
        }
        let (head, rest) = self.rest.split_at(n);
        self.rest = rest;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], NetworkError> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    /// One byte.
    pub fn read_u8(&mut self) -> Result<u8, NetworkError> {
        Ok(self.array::<1>()?[0])
    }

    /// A boolean; any byte other than 0 or 1 is refused.
    pub fn read_bool(&mut self) -> Result<bool, NetworkError> {
        match self.read_u8()? {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(NetworkError::Invalid(format!("boolean byte {other}"))),
        }
    }

    /// A big-endian 32-bit integer.
    pub fn read_i32(&mut self) -> Result<i32, NetworkError> {
        Ok(i32::from_be_bytes(self.array()?))
    }

    /// A big-endian 64-bit integer.
    pub fn read_i64(&mut self) -> Result<i64, NetworkError> {
        Ok(i64::from_be_bytes(self.array()?))
    }

    /// A big-endian 32-bit float.
    pub fn read_f32(&mut self) -> Result<f32, NetworkError> {
        Ok(f32::from_be_bytes(self.array()?))
    }

    /// A big-endian 64-bit float.
    pub fn read_f64(&mut self) -> Result<f64, NetworkError> {
        Ok(f64::from_be_bytes(self.array()?))
    }

    /// A variable-length integer of at most five bytes that fits 32 bits.
    pub fn read_var_u32(&mut self) -> Result<u32, NetworkError> {
        let mut value = 0u32;
        for i in 0..5 {
            let byte = self.read_u8()?;
            if i == 4 && byte & 0xf0 != 0 {
                return Err(NetworkError::BadVarInt);
            }
            value |= u32::from(byte & 0x7f) << (7 * i);
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(NetworkError::BadVarInt)
    }

    /// A length-prefixed byte array of at most `max` bytes. The limit is checked before the bytes are read.
    pub fn read_bytes(&mut self, max: usize) -> Result<&'a [u8], NetworkError> {
        let len = self.read_var_u32()? as usize;
        if len > max {
            return Err(NetworkError::TooLong { len, max });
        }
        self.take(len)
    }

    /// A length-prefixed UTF-8 string of at most `max` bytes.
    pub fn read_str(&mut self, max: usize) -> Result<&'a str, NetworkError> {
        std::str::from_utf8(self.read_bytes(max)?).map_err(|_| NetworkError::BadUtf8)
    }

    /// An identifier.
    pub fn read_identifier(&mut self) -> Result<Identifier, NetworkError> {
        Identifier::parse(self.read_str(256)?).map_err(|e| NetworkError::Invalid(e.to_string()))
    }

    /// A block position.
    pub fn read_block_pos(&mut self) -> Result<BlockPos, NetworkError> {
        Ok(BlockPos::new(
            self.read_i32()?,
            self.read_i32()?,
            self.read_i32()?,
        ))
    }
}

/// A value that travels over a channel.
pub trait Packet: Sized {
    /// Writes the packet's fields.
    fn write(&self, out: &mut PacketWriter);

    /// Reads the packet's fields, in the order [`Packet::write`] wrote them.
    fn read(input: &mut PacketReader<'_>) -> Result<Self, NetworkError>;
}

/// Writes `packet` into a fresh payload.
#[must_use]
pub fn encode<P: Packet>(packet: &P) -> Vec<u8> {
    let mut out = PacketWriter::new();
    packet.write(&mut out);
    out.finish()
}

type Erased<C> = Box<dyn Fn(&C, &[u8]) -> Result<(), NetworkError> + Send + Sync>;

/// Routes payloads to handlers by channel and direction. `C` is whatever context a handler needs,
/// such as who sent the packet.
pub struct Network<C> {
    routes: Vec<(Identifier, Direction, Erased<C>)>,
}

impl<C> Default for Network<C> {
    fn default() -> Self {
        Self { routes: Vec::new() }
    }
}

impl<C> Network<C> {
    /// A router with no channels.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `handler` for packets of type `P` arriving on `channel` going `direction`.
    pub fn register<P: Packet + 'static>(
        &mut self,
        channel: Identifier,
        direction: Direction,
        handler: impl Fn(&C, P) + Send + Sync + 'static,
    ) -> Result<(), NetworkError> {
        if self
            .routes
            .iter()
            .any(|(c, d, _)| *c == channel && *d == direction)
        {
            return Err(NetworkError::Duplicate(channel.to_string()));
        }
        let erased: Erased<C> = Box::new(move |ctx, payload| {
            let mut reader = PacketReader::new(payload);
            let packet = P::read(&mut reader)?;
            reader.finish()?;
            handler(ctx, packet);
            Ok(())
        });
        self.routes.push((channel, direction, erased));
        Ok(())
    }

    /// Whether a handler is registered for `channel` going `direction`.
    #[must_use]
    pub fn handles(&self, channel: &Identifier, direction: Direction) -> bool {
        self.routes
            .iter()
            .any(|(c, d, _)| c == channel && *d == direction)
    }

    /// Decodes `payload` and calls the channel's handler. The handler is not called for a payload
    /// that is oversized, malformed, or has bytes left over.
    pub fn dispatch(
        &self,
        channel: &Identifier,
        direction: Direction,
        ctx: &C,
        payload: &[u8],
    ) -> Result<(), NetworkError> {
        let max = direction.max_payload();
        if payload.len() > max {
            return Err(NetworkError::TooLarge {
                len: payload.len(),
                max,
            });
        }
        let (_, _, route) = self
            .routes
            .iter()
            .find(|(c, d, _)| c == channel && *d == direction)
            .ok_or_else(|| NetworkError::UnknownChannel(channel.to_string()))?;
        route(ctx, payload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn id(text: &str) -> Identifier {
        Identifier::parse(text).unwrap()
    }

    #[derive(Debug, PartialEq)]
    struct Teleport {
        pos: BlockPos,
        reason: String,
        silent: bool,
    }

    impl Packet for Teleport {
        fn write(&self, out: &mut PacketWriter) {
            out.write_block_pos(self.pos);
            out.write_str(&self.reason);
            out.write_bool(self.silent);
        }
        fn read(input: &mut PacketReader<'_>) -> Result<Self, NetworkError> {
            Ok(Self {
                pos: input.read_block_pos()?,
                reason: input.read_str(64)?.to_owned(),
                silent: input.read_bool()?,
            })
        }
    }

    fn sample() -> Teleport {
        Teleport {
            pos: BlockPos::new(1, -64, 30_000_000),
            reason: "spawn".into(),
            silent: true,
        }
    }

    #[test]
    fn var_ints_round_trip_and_match_minecraft_sizes() {
        for (value, size) in [
            (0u32, 1),
            (127, 1),
            (128, 2),
            (300, 2),
            (16_383, 2),
            (16_384, 3),
            (2_097_151, 3),
            (u32::MAX, 5),
        ] {
            let mut w = PacketWriter::new();
            w.write_var_u32(value);
            let bytes = w.finish();
            assert_eq!(bytes.len(), size, "{value}");
            assert_eq!(PacketReader::new(&bytes).read_var_u32(), Ok(value));
        }
        let mut w = PacketWriter::new();
        w.write_var_u32(300);
        assert_eq!(
            w.finish(),
            [0xac, 0x02],
            "the bytes Minecraft writes for 300"
        );
    }

    #[test]
    fn a_malformed_var_int_is_refused() {
        assert_eq!(
            PacketReader::new(&[0x80, 0x80, 0x80, 0x80, 0x80, 0x01]).read_var_u32(),
            Err(NetworkError::BadVarInt)
        );
        assert_eq!(
            PacketReader::new(&[0xff, 0xff, 0xff, 0xff, 0x1f]).read_var_u32(),
            Err(NetworkError::BadVarInt)
        );
        assert_eq!(
            PacketReader::new(&[0x80]).read_var_u32(),
            Err(NetworkError::Eof)
        );
    }

    #[test]
    fn fixed_size_numbers_are_big_endian_and_round_trip() {
        let mut w = PacketWriter::new();
        w.write_i32(0x0102_0304);
        w.write_i64(-2);
        w.write_f32(1.5);
        w.write_f64(-0.25);
        let bytes = w.finish();
        assert_eq!(&bytes[..4], [1, 2, 3, 4]);
        let mut r = PacketReader::new(&bytes);
        assert_eq!(
            (r.read_i32(), r.read_i64(), r.read_f32(), r.read_f64()),
            (Ok(0x0102_0304), Ok(-2), Ok(1.5), Ok(-0.25))
        );
        assert_eq!(r.finish(), Ok(()));
    }

    #[test]
    fn strings_are_limited_before_they_are_read() {
        let mut w = PacketWriter::new();
        w.write_str("hello");
        let bytes = w.finish();
        assert_eq!(PacketReader::new(&bytes).read_str(5), Ok("hello"));
        assert_eq!(
            PacketReader::new(&bytes).read_str(4),
            Err(NetworkError::TooLong { len: 5, max: 4 })
        );
        // A claimed length far beyond the payload is refused by the limit, not by trying to allocate.
        assert_eq!(
            PacketReader::new(&[0xff, 0xff, 0xff, 0xff, 0x07]).read_str(16),
            Err(NetworkError::TooLong {
                len: i32::MAX as usize,
                max: 16
            })
        );
        assert_eq!(
            PacketReader::new(&[2, 0xff, 0xfe]).read_str(8),
            Err(NetworkError::BadUtf8)
        );
        assert_eq!(
            PacketReader::new(&[5, b'h']).read_str(8),
            Err(NetworkError::Eof)
        );
    }

    #[test]
    fn a_bool_other_than_zero_or_one_is_refused() {
        assert_eq!(PacketReader::new(&[1]).read_bool(), Ok(true));
        assert!(matches!(
            PacketReader::new(&[2]).read_bool(),
            Err(NetworkError::Invalid(_))
        ));
    }

    #[test]
    fn a_packet_goes_through_the_router_as_a_typed_value() {
        let seen = std::sync::Arc::new(Mutex::new(Vec::<Teleport>::new()));
        let sink = std::sync::Arc::clone(&seen);
        let mut net = Network::<()>::new();
        net.register(
            id("sapi:teleport"),
            Direction::ToClient,
            move |(), p: Teleport| {
                sink.lock().unwrap().push(p);
            },
        )
        .unwrap();
        net.dispatch(
            &id("sapi:teleport"),
            Direction::ToClient,
            &(),
            &encode(&sample()),
        )
        .unwrap();
        assert_eq!(*seen.lock().unwrap(), vec![sample()]);
    }

    #[test]
    fn the_handler_receives_the_context() {
        let mut net = Network::<Mutex<Vec<String>>>::new();
        net.register(
            id("sapi:teleport"),
            Direction::ToServer,
            |ctx, p: Teleport| ctx.lock().unwrap().push(p.reason),
        )
        .unwrap();
        let log = Mutex::new(Vec::new());
        net.dispatch(
            &id("sapi:teleport"),
            Direction::ToServer,
            &log,
            &encode(&sample()),
        )
        .unwrap();
        assert_eq!(*log.lock().unwrap(), ["spawn"]);
    }

    #[test]
    fn a_bad_payload_never_reaches_the_handler() {
        let mut net = Network::<Mutex<u32>>::new();
        net.register(
            id("sapi:teleport"),
            Direction::ToServer,
            |ctx, _: Teleport| *ctx.lock().unwrap() += 1,
        )
        .unwrap();
        let calls = Mutex::new(0);
        let good = encode(&sample());
        let mut trailing = good.clone();
        trailing.push(0);
        let channel = id("sapi:teleport");
        assert_eq!(
            net.dispatch(
                &channel,
                Direction::ToServer,
                &calls,
                &good[..good.len() - 1]
            ),
            Err(NetworkError::Eof)
        );
        assert_eq!(
            net.dispatch(&channel, Direction::ToServer, &calls, &trailing),
            Err(NetworkError::Trailing(1))
        );
        assert_eq!(*calls.lock().unwrap(), 0);
        net.dispatch(&channel, Direction::ToServer, &calls, &good)
            .unwrap();
        assert_eq!(*calls.lock().unwrap(), 1);
    }

    #[test]
    fn size_limits_follow_the_direction() {
        let mut net = Network::<()>::new();
        net.register(id("sapi:blob"), Direction::ToServer, |(), _: Blob| {})
            .unwrap();
        net.register(id("sapi:blob"), Direction::ToClient, |(), _: Blob| {})
            .unwrap();
        let big = vec![0u8; MAX_TO_SERVER + 1];
        assert_eq!(
            net.dispatch(&id("sapi:blob"), Direction::ToServer, &(), &big),
            Err(NetworkError::TooLarge {
                len: MAX_TO_SERVER + 1,
                max: MAX_TO_SERVER
            })
        );
        // The same size is within the larger client limit; it then fails as a packet, not by size.
        assert_ne!(
            net.dispatch(&id("sapi:blob"), Direction::ToClient, &(), &big),
            Err(NetworkError::TooLarge {
                len: big.len(),
                max: MAX_TO_CLIENT
            })
        );
    }

    struct Blob;
    impl Packet for Blob {
        fn write(&self, _: &mut PacketWriter) {}
        fn read(input: &mut PacketReader<'_>) -> Result<Self, NetworkError> {
            input.read_u8().map(|_| Blob)
        }
    }

    #[test]
    fn channels_are_per_direction_and_may_not_repeat() {
        let mut net = Network::<()>::new();
        net.register(id("sapi:a"), Direction::ToServer, |(), _: Blob| {})
            .unwrap();
        assert_eq!(
            net.register(id("sapi:a"), Direction::ToServer, |(), _: Blob| {}),
            Err(NetworkError::Duplicate("sapi:a".into()))
        );
        assert!(net
            .register(id("sapi:a"), Direction::ToClient, |(), _: Blob| {})
            .is_ok());
        assert!(net.handles(&id("sapi:a"), Direction::ToClient));
        assert!(!net.handles(&id("sapi:b"), Direction::ToClient));
    }

    #[test]
    fn an_unknown_channel_is_reported() {
        let net = Network::<()>::new();
        assert_eq!(
            net.dispatch(&id("sapi:none"), Direction::ToServer, &(), &[]),
            Err(NetworkError::UnknownChannel("sapi:none".into()))
        );
    }

    #[test]
    fn an_identifier_in_a_packet_is_checked() {
        let mut w = PacketWriter::new();
        w.write_identifier(&id("mod:thing"));
        w.write_str("Bad:Id");
        let bytes = w.finish();
        let mut r = PacketReader::new(&bytes);
        assert_eq!(r.read_identifier(), Ok(id("mod:thing")));
        assert!(matches!(r.read_identifier(), Err(NetworkError::Invalid(_))));
    }
}
