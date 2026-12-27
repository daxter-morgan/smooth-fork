//! What Docker says about its containers, and how it is asked. It speaks HTTP over a pipe of this computer.
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Life {
    Running,
    Paused,
    /// On its way up again, or down.
    Between,
    Idle,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Container {
    pub id: String,
    pub name: String,
    /// The project of Compose it belongs to, or its image.
    pub from: String,
    pub life: Life,
    pub sick: bool,
    /// In the words of Docker, such as "Up 3 hours".
    pub status: String,
    /// Where its page is, if it has one.
    pub port: Option<u16>,
}
impl Container {
    /// The beginning of its id, which is enough to tell it from the others. Its place in the list changes.
    pub fn key(&self) -> u64 {
        u64::from_str_radix(&self.id[..self.id.len().min(16)], 16).unwrap_or(0)
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Engine {
    #[default]
    Unknown,
    /// Docker is not on this computer.
    Missing,
    Asleep,
    /// It is there, but does not answer yet.
    Silent,
    Ready(Vec<Container>),
}
impl Engine {
    pub fn all(&self) -> &[Container] {
        if let Engine::Ready(v) = self {
            v
        } else {
            &[]
        }
    }
    pub fn running(&self) -> usize {
        self.all().iter().filter(|c| c.life != Life::Idle).count()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Start,
    Stop,
    Restart,
    Resume,
}
/// Why an order was not carried out.
#[derive(Clone, Debug, PartialEq)]
pub enum No {
    /// Docker would delete the container as soon as it stops.
    Vanishes,
    /// In the words of Docker, if it said any.
    Said(String),
}

/// Ids are letters and digits. Anything else could ask for something else.
fn sound(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_hexdigit())
}
pub fn request(method: &str, path: &str) -> String {
    format!("{method} {path} HTTP/1.1\r\nHost: docker\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
}
pub const LIST: &str = "/containers/json?all=1";
/// Only what changes the list. Checks of health alone would come every few seconds. The braces are encoded.
pub const EVENTS: &str = "/events?filters=%7B%22type%22%3A%5B%22container%22%5D%2C%22event%22%3A%5B%22create%22%2C%22start%22%2C%22die%22%2C%22stop%22%2C%22pause%22%2C%22unpause%22%2C%22destroy%22%2C%22rename%22%2C%22health_status%22%5D%7D";

pub fn order(id: &str, o: Order) -> Option<String> {
    let verb = match o {
        Order::Start => "start",
        Order::Stop => "stop",
        Order::Restart => "restart",
        Order::Resume => "unpause",
    };
    sound(id).then(|| request("POST", &format!("/containers/{id}/{verb}")))
}
pub fn inspect(id: &str) -> Option<String> {
    sound(id).then(|| request("GET", &format!("/containers/{id}/json")))
}

/// The number and the text of an answer that has come whole.
pub fn answer(b: &[u8]) -> Option<(u16, String)> {
    let end = b.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&b[..end]).to_ascii_lowercase();
    let status = head.lines().next()?.split(' ').nth(1)?.parse().ok()?;
    let body = &b[end + 4..];
    let whole = if head.lines().any(|l| l.starts_with("transfer-encoding:") && l.contains("chunked")) { unchunk(body)? } else { body.to_vec() };
    Some((status, String::from_utf8_lossy(&whole).into_owned()))
}
fn unchunk(mut b: &[u8]) -> Option<Vec<u8>> {
    let mut all = vec![];
    loop {
        let n = b.windows(2).position(|w| w == b"\r\n")?;
        let size = std::str::from_utf8(&b[..n]).ok()?.split(';').next()?.trim();
        let size = usize::from_str_radix(size, 16).ok()?;
        if size == 0 {
            return Some(all);
        }
        b = &b[n + 2..];
        all.extend_from_slice(b.get(..size)?);
        b = b.get(size.checked_add(2)?..)?;
    }
}
/// What Docker says went wrong.
pub fn complaint(body: &str) -> String {
    let v: Option<Value> = serde_json::from_str(body).ok();
    v.and_then(|v| Some(v["message"].as_str()?.lines().next()?.trim().to_string())).unwrap_or_default()
}
/// Whether this one is deleted once it stops.
pub fn vanishes(body: &str) -> Option<bool> {
    serde_json::from_str::<Value>(body).ok()?["HostConfig"]["AutoRemove"].as_bool()
}

/// Ports inside of containers behind which there is no page: databases, queues, mail and the like.
const NO_PAGE: &[u64] = &[21, 22, 25, 53, 389, 465, 587, 636, 993, 1433, 1521, 1883, 2181, 3306, 5432, 5672, 6379, 9042, 9092, 11211, 27017];

/// All the containers: those that run first, and those of one project together.
pub fn containers(body: &str) -> Option<Vec<Container>> {
    let v: Value = serde_json::from_str(body).ok()?;
    let mut all: Vec<Container> = v.as_array()?.iter().filter_map(container).collect();
    all.sort_by_cached_key(|c| (c.life == Life::Idle, c.from.to_lowercase(), c.name.to_lowercase(), c.id.clone()));
    Some(all)
}
fn container(v: &Value) -> Option<Container> {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let id = text(&v["Id"]);
    if !sound(&id) {
        return None;
    }
    let label = |k: &str| v["Labels"][k].as_str().filter(|s| !s.is_empty());
    let own = v["Names"][0].as_str().unwrap_or("").trim_start_matches('/');
    let own = if own.is_empty() { &id[..id.len().min(12)] } else { own };
    // Images hand their labels down, but only Compose itself numbers a container. Any other goes by its own name, or
    // it would pass for the one of the project. So does one that was made for a single run.
    let number = label("com.docker.compose.container-number").filter(|_| label("com.docker.compose.oneoff") != Some("True"));
    let (name, from) = match (label("com.docker.compose.project"), label("com.docker.compose.service"), number) {
        // One of several of the same kind keeps its number.
        (Some(p), Some(s), Some(n)) => (if n == "1" { s.to_string() } else { format!("{s} {n}") }, p.to_string()),
        _ => (own.to_string(), text(&v["Image"])),
    };
    let status = text(&v["Status"]);
    let life = match v["State"].as_str().unwrap_or("") {
        "running" => Life::Running,
        "paused" => Life::Paused,
        "restarting" | "removing" | "stopping" => Life::Between,
        _ => Life::Idle,
    };
    let sick = life == Life::Running && status.contains("(unhealthy)");
    let ports = v["Ports"].as_array().into_iter().flatten();
    let port =
        ports.filter(|p| p["Type"] == "tcp" && !NO_PAGE.contains(&p["PrivatePort"].as_u64().unwrap_or(0))).filter_map(|p| u16::try_from(p["PublicPort"].as_u64()?).ok()).filter(|p| *p > 0).min();
    Some(Container { id, name, from, life, sick, status, port: port.filter(|_| life == Life::Running) })
}

#[cfg(test)]
mod tests {
    use super::*;
    const SOME: &str = r#"[
        {"Id":"aa11","Names":["/old-db"],"Image":"postgres:17","State":"exited","Status":"Exited (0) 2 days ago","Ports":[],"Labels":{}},
        {"Id":"bb22","Names":["/shop-web-1"],"Image":"shop-web","State":"running","Status":"Up 3 hours (unhealthy)",
         "Ports":[{"PrivatePort":443,"Type":"tcp"},{"IP":"::","PrivatePort":80,"PublicPort":8080,"Type":"tcp"}],
         "Labels":{"com.docker.compose.project":"shop","com.docker.compose.service":"web","com.docker.compose.container-number":"1"}},
        {"Id":"cc33","Names":["/shop-db-2"],"Image":"mysql","State":"paused","Status":"Up 3 hours (Paused)",
         "Ports":[{"PrivatePort":3306,"PublicPort":3306,"Type":"tcp"}],
         "Labels":{"com.docker.compose.project":"shop","com.docker.compose.service":"db","com.docker.compose.container-number":"2"}},
        {"Id":"../../evil","Names":["/x"],"State":"running"}]"#;

    #[test]
    fn the_list_is_read_and_sorted() {
        let v = containers(SOME).unwrap();
        assert_eq!(
            v.iter().map(|c| (c.name.as_str(), c.from.as_str(), c.life)).collect::<Vec<_>>(),
            [("db 2", "shop", Life::Paused), ("web", "shop", Life::Running), ("old-db", "postgres:17", Life::Idle)]
        );
        assert_eq!(v[1].key(), 0xbb22);
        assert_eq!((v[1].port, v[1].sick), (Some(8080), true));
        assert_eq!(v[0].port, None, "a database has no page");
        assert_eq!(Engine::Ready(v).running(), 2);
        assert_eq!(containers("[]"), Some(vec![]));
        assert_eq!(containers(r#"{"message":"starting"}"#), None);
    }
    #[test]
    fn a_copy_does_not_pass_for_the_original() {
        let labels = r#""com.docker.compose.project":"shop","com.docker.compose.service":"web""#;
        let v = containers(&format!(
            r#"[{{"Id":"a1","Names":["/my-try"],"Image":"shop-web","Labels":{{{labels}}}}},
            {{"Id":"a2","Names":["/shop-web-run-1f"],"Image":"shop-web","Labels":{{{labels},"com.docker.compose.container-number":"1","com.docker.compose.oneoff":"True"}}}}]"#
        ));
        assert_eq!(v.unwrap().iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["my-try", "shop-web-run-1f"]);
    }
    #[test]
    fn answers_come_in_pieces_or_whole() {
        let a = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\n[{\"a\r\n5;x=1\r\n\":1}]\r\n0\r\n\r\n";
        assert_eq!(answer(a), Some((200, "[{\"a\":1}]".into())));
        assert_eq!(answer(b"HTTP/1.1 304 Not Modified\r\n\r\n"), Some((304, String::new())));
        // Cut off, or nonsense.
        assert_eq!(answer(&a[..a.len() - 12]), None);
        assert_eq!(answer(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nffffffffffffffff\r\nx"), None);
        assert_eq!(answer(b"hello"), None);
        assert_eq!(complaint(r#"{"message":"port is already allocated\nmore"}"#), "port is already allocated");
        assert_eq!(complaint("<html>"), "");
        assert_eq!(vanishes(r#"{"HostConfig":{"AutoRemove":true}}"#), Some(true));
    }
    #[test]
    fn only_ids_get_into_an_order() {
        assert!(order("bb22", Order::Resume).unwrap().starts_with("POST /containers/bb22/unpause HTTP/1.1\r\n"));
        for bad in ["", "a/../b", "a b", "a\r\nx", "json?force=1"] {
            assert!(order(bad, Order::Stop).is_none() && inspect(bad).is_none(), "{bad}");
        }
    }
}
