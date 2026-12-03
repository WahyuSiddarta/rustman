//! MQTT client behaviour on the wire against a loopback broker.
use rustman_http::mqtt::{self, Update};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;

// All packets in this fixture fit in a single MQTT remaining-length byte.
async fn packet(stream: &mut TcpStream, expected: u8) -> Vec<u8> {
    assert_eq!(stream.read_u8().await.unwrap(), expected);
    let len = stream.read_u8().await.unwrap();
    assert!(len < 128);
    let mut data = vec![0; usize::from(len)];
    stream.read_exact(&mut data).await.unwrap();
    data
}

#[tokio::test]
async fn broker_session() {
    timeout(Duration::from_secs(10), exchange()).await.unwrap();
}

async fn exchange() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("mqtt://{}", listener.local_addr().unwrap());
    let broker = tokio::spawn(async move {
        let (mut peer, _) = listener.accept().await.unwrap();
        let connect = packet(&mut peer, 0x10).await;
        assert_eq!(&connect[..8], b"\x00\x04MQTT\x04\xc2");
        assert!(connect.ends_with(b"\x00\x04user\x00\x04pass"));
        peer.write_all(&[0x20, 2, 0, 0]).await.unwrap();
        let sub = packet(&mut peer, 0x82).await;
        assert_eq!(&sub[2..], b"\x00\x01#\x00");
        peer.write_all(&[0x90, 3, sub[0], sub[1], 0]).await.unwrap();

        let published = packet(&mut peer, 0x30).await;
        assert_eq!(published, b"\x00\x04demohello");
        peer.write_all(b"\x30\x0b\x00\x04demohello").await.unwrap();

        let unsub = packet(&mut peer, 0xa2).await;
        assert_eq!(&unsub[2..], b"\x00\x01#");
        peer.write_all(&[0xb0, 2, unsub[0], unsub[1]])
            .await
            .unwrap();
        assert!(packet(&mut peer, 0xe0).await.is_empty());
    });

    let (client, mut session) = mqtt::connect(&url, "user", "pass").await.unwrap();
    assert!(client.publish("#", "invalid").is_err());
    assert!(client.subscription("bad/#/filter", true).is_err());
    client.subscription("#", true).unwrap();
    assert!(
        matches!(session.next_update().await.unwrap(), Update::Notice(n) if n == "Subscription accepted")
    );
    client.publish("demo", "hello").unwrap();
    assert!(
        matches!(session.next_update().await.unwrap(), Update::Publication { topic, payload } if topic == "demo" && payload == b"hello")
    );
    client.subscription("#", false).unwrap();
    assert!(
        matches!(session.next_update().await.unwrap(), Update::Notice(n) if n == "Unsubscribed")
    );
    assert!(client.disconnect());
    assert!(matches!(
        session.next_update().await.unwrap(),
        Update::Closed
    ));
    broker.await.unwrap();
}
