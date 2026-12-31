//! Handshake state: ClientIntentionPacket.
use crate::{
    buf::{Codec, Reader, StrN, UShort, VarInt, Writer},
    packet, packet_enum,
};

/// ClientIntent ids.
pub const STATUS: i32 = 1;
pub const LOGIN: i32 = 2;
pub const TRANSFER: i32 = 3;

/// `ClientIntent.byId`: only STATUS, LOGIN and TRANSFER exist; any other
/// number is refused as vanilla's `IllegalArgumentException`.
pub fn by_id(id: i32) -> crate::Result<i32> {
    match id {
        STATUS | LOGIN | TRANSFER => Ok(id),
        _ => Err(crate::Error::new(format!(
            "Unknown connection intent: {id}"
        ))),
    }
}

/// ClientIntent.id / byId on the wire: a VarInt validated on read.
pub struct Intent;
impl Codec<i32> for Intent {
    fn read(r: &mut Reader) -> crate::Result<i32> {
        by_id(r.varint()?)
    }
    fn write(v: &i32, w: &mut Writer) {
        w.varint(*v);
    }
}

packet!(Intention {
    protocol: i32 => VarInt,
    host: String => StrN<255>,
    port: u16 => UShort,
    intent: i32 => Intent,
});

packet_enum!(Serverbound, crate::ids::handshake::serverbound { Intention(Intention) = INTENTION });

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intention_bytes() {
        let p = Serverbound::Intention(Intention {
            protocol: 777,
            host: "localhost".into(),
            port: 25565,
            intent: LOGIN,
        });
        let body = p.encode();
        assert_eq!(body[0], 0);
        assert_eq!(&body[1..3], &[0x89, 0x06]);
        assert_eq!(&body[body.len() - 3..], &[0x63, 0xdd, 2]);
        crate::packets::round_trip(p, Serverbound::encode, Serverbound::decode);
    }

    #[test]
    fn unknown_intent_is_refused() {
        for id in [STATUS, LOGIN, TRANSFER] {
            assert_eq!(by_id(id).unwrap(), id);
        }
        for id in [i32::MIN, -1, 0, 4, i32::MAX] {
            assert!(by_id(id).is_err(), "{id}");
            let body = Serverbound::Intention(Intention {
                protocol: 777,
                host: "localhost".into(),
                port: 25565,
                intent: id,
            })
            .encode();
            assert_eq!(body[0], 0);
            assert!(Serverbound::decode(0, &body[1..]).is_err(), "{id}");
        }
    }
}
