//! MQTT 3.1.1 sessions over TCP or certificate-verified TLS.
use std::time::Duration;

use reqwest::Url;
use rumqttc::{AsyncClient, Event, EventLoop, Incoming, MqttOptions, Outgoing, QoS, Transport};

#[derive(Clone, Debug)]
pub struct Handle(AsyncClient);

pub enum Update {
    Publication { topic: String, payload: Vec<u8> },
    Notice(String),
    Closed,
}

impl Handle {
    pub fn publish(&self, topic: &str, payload: &str) -> Result<(), String> {
        if !valid_name(topic) || !rumqttc::valid_topic(topic) {
            return Err("Enter a publish topic without wildcards.".into());
        }
        if payload.len() + topic.len() + 8 > PACKET_LIMIT {
            return Err("MQTT publication exceeds the 1 MiB packet limit.".into());
        }
        self.0
            .try_publish(topic, QoS::AtMostOnce, false, payload.as_bytes())
            .map_err(|_| "MQTT send queue is full or closed.".into())
    }

    pub fn subscription(&self, filter: &str, subscribe: bool) -> Result<(), String> {
        if !valid_name(filter) || !rumqttc::valid_filter(filter) {
            return Err("Enter a valid MQTT topic filter.".into());
        }
        let result = if subscribe {
            self.0.try_subscribe(filter, QoS::AtMostOnce)
        } else {
            self.0.try_unsubscribe(filter)
        };
        result.map_err(|_| "MQTT send queue is full or closed.".into())
    }

    pub fn disconnect(&self) -> bool {
        self.0.try_disconnect().is_ok()
    }
}

const PACKET_LIMIT: usize = 1024 * 1024;

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= usize::from(u16::MAX) && !name.contains('\0')
}

fn options(endpoint: &str, username: &str, password: &str) -> Result<MqttOptions, String> {
    let url = Url::parse(endpoint).map_err(|_| "Enter a valid broker URL.")?;
    let port = match url.scheme() {
        "mqtt" => 1883,
        "mqtts" => 8883,
        _ => return Err("Use mqtt:// or mqtts:// for a broker.".into()),
    };
    let host = url.host_str().ok_or("Enter a broker hostname.")?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Enter broker credentials in the username and password fields.".into());
    }
    if !matches!(url.path(), "" | "/") || url.query().is_some() || url.fragment().is_some() {
        return Err(
            "Use the broker host and optional port in the URL. Enter the topic separately.".into(),
        );
    }
    let id = uuid::Uuid::new_v4().simple().to_string();
    let mut opts = MqttOptions::new(
        &id[..23],
        host.trim_matches(['[', ']']),
        url.port().unwrap_or(port),
    );
    opts.set_keep_alive(Duration::from_secs(30));
    opts.set_max_packet_size(PACKET_LIMIT, PACKET_LIMIT);
    if !username.is_empty() {
        if !valid_name(username) || password.len() > usize::from(u16::MAX) {
            return Err("Invalid MQTT credentials.".into());
        }
        opts.set_credentials(username, password);
    } else if !password.is_empty() {
        return Err("Enter a username for this password.".into());
    }
    if url.scheme() == "mqtts" {
        crate::websocket::ensure_crypto_provider();
        let mut roots = rustls::RootCertStore::empty();
        roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
        if roots.is_empty() {
            return Err("No trusted TLS certificates are available.".into());
        }
        let tls = rustls::ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth();
        opts.set_transport(Transport::tls_with_config(tls.into()));
    }
    Ok(opts)
}

pub struct Session(EventLoop);

pub async fn connect(
    endpoint: &str,
    username: &str,
    password: &str,
) -> Result<(Handle, Session), String> {
    let (client, mut events) = AsyncClient::new(options(endpoint, username, password)?, 64);
    match events.poll().await.map_err(|e| e.to_string())? {
        Event::Incoming(Incoming::ConnAck(_)) => Ok((Handle(client), Session(events))),
        _ => Err("Broker did not acknowledge the connection.".into()),
    }
}

impl Session {
    pub async fn next_update(&mut self) -> Result<Update, String> {
        loop {
            match self.0.poll().await.map_err(|e| e.to_string())? {
                Event::Incoming(Incoming::Publish(p)) => {
                    return Ok(Update::Publication {
                        topic: p.topic,
                        payload: p.payload.to_vec(),
                    });
                }
                Event::Incoming(Incoming::SubAck(ack)) => {
                    let failed = ack
                        .return_codes
                        .contains(&rumqttc::SubscribeReasonCode::Failure);
                    return Ok(Update::Notice(
                        if failed {
                            "Subscription rejected"
                        } else {
                            "Subscription accepted"
                        }
                        .into(),
                    ));
                }
                Event::Incoming(Incoming::UnsubAck(_)) => {
                    return Ok(Update::Notice("Unsubscribed".into()));
                }
                Event::Outgoing(Outgoing::Disconnect) | Event::Incoming(Incoming::Disconnect) => {
                    return Ok(Update::Closed);
                }
                _ => {}
            }
        }
    }
}
