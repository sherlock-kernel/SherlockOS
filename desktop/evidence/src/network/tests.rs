use std::cell::RefCell;

use super::*;

/// A name in wire format.
fn name(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for label in text.split('.') {
        out.push(label.len() as u8);
        out.extend(label.as_bytes());
    }
    out.push(0);
    out
}

fn record(owner: &[u8], kind: u16, data: &[u8]) -> Vec<u8> {
    let mut out = owner.to_vec();
    out.extend(kind.to_be_bytes());
    out.extend([0, 1, 0, 0, 0, 120]);
    out.extend((data.len() as u16).to_be_bytes());
    out.extend(data);
    out
}

/// An mDNS answer holding `records`.
fn answer(records: &[Vec<u8>]) -> Vec<u8> {
    let mut packet = vec![0, 0, 0x84, 0, 0, 0, 0, records.len() as u8, 0, 0, 0, 0];
    for r in records {
        packet.extend(r);
    }
    packet
}

fn srv(host: &str) -> Vec<u8> {
    let mut data = vec![0, 0, 0, 0, 1, 189];
    data.extend(name(host));
    data
}

fn ip(text: &str) -> Ipv4Addr {
    text.parse().expect("address")
}

#[test]
fn an_mdns_answer_names_its_servers() {
    let mut packet = vec![0, 0, 0x84, 0, 0, 0, 0, 2, 0, 0, 0, 0];
    // PTR _smb._tcp.local -> NAS du salon._smb._tcp.local, the service name compressed.
    let service = packet.len();
    packet.extend(record(
        &name("_smb._tcp.local"),
        12,
        &[
            name("NAS du salon")
                .split_last()
                .map(|(_, l)| l.to_vec())
                .unwrap_or_default(),
            vec![0xC0, service as u8],
        ]
        .concat(),
    ));
    // SRV for that instance -> nas.local, port 445.
    packet.extend(record(
        &name("NAS du salon._smb._tcp.local"),
        33,
        &srv("nas.local"),
    ));
    let mut records = Records::default();
    records.read(&packet);
    let servers = records.smb_servers();
    assert_eq!(
        servers,
        [Server {
            name: "NAS du salon".into(),
            host: "nas.local".into(),
            ..Server::default()
        }]
    );
    assert_eq!(servers[0].uri(), "smb://nas.local/");
    assert_eq!(servers[0].address_hint(), None);
}

/// Lot E-32: the address record gives a server's address, `_device-info._tcp` what it is,
/// even when they come in another packet.
#[test]
fn an_mdns_server_gets_its_address_and_its_kind() {
    let mut records = Records::default();
    records.read(&answer(&[
        record(
            &name("_smb._tcp.local"),
            12,
            &name("Disques._smb._tcp.local"),
        ),
        record(&name("Disques._smb._tcp.local"), 33, &srv("ds220.local")),
    ]));
    let mut txt = vec![12];
    txt.extend(b"model=Xserve");
    records.read(&answer(&[
        record(&name("ds220.local"), 1, &[192, 168, 1, 30]),
        record(&name("Disques._device-info._tcp.local"), 16, &txt),
    ]));
    let servers = records.smb_servers();
    assert_eq!(servers.len(), 1);
    assert_eq!(servers[0].address, Some(ip("192.168.1.30")));
    assert_eq!(servers[0].kind, Kind::Nas);
    assert_eq!(servers[0].address_hint().as_deref(), Some("192.168.1.30"));
    assert_eq!(kind_of_model("MacBookPro18,3"), Kind::Computer);
    assert_eq!(kind_of_model("TimeCapsule8,119"), Kind::Nas);
    assert_eq!(kind_of_model(""), Kind::Unknown);
}

/// mDNS names an address by its workstation service first, then by a reverse answer, then by
/// an address record.
#[test]
fn mdns_names_addresses_best_first() {
    let mut records = Records::default();
    records.read(&answer(&[
        record(
            &name("_workstation._tcp.local"),
            12,
            &name("atelier [aa:bb:cc:dd:ee:ff]._workstation._tcp.local"),
        ),
        record(
            &name("atelier [aa:bb:cc:dd:ee:ff]._workstation._tcp.local"),
            33,
            &srv("atelier-linux.local"),
        ),
        record(&name("atelier-linux.local"), 1, &[10, 0, 0, 5]),
        record(&name("6.0.0.10.in-addr.arpa"), 12, &name("salon.local")),
        record(&name("imprimante.local"), 1, &[10, 0, 0, 6]),
        record(&name("bureau.local"), 1, &[10, 0, 0, 7]),
    ]));
    let names = records.names();
    assert_eq!(
        names.get(&ip("10.0.0.5")).map(String::as_str),
        Some("atelier")
    );
    assert_eq!(
        names.get(&ip("10.0.0.6")).map(String::as_str),
        Some("salon")
    );
    assert_eq!(
        names.get(&ip("10.0.0.7")).map(String::as_str),
        Some("bureau")
    );
    assert_eq!(
        reverse_name(ip("10.169.128.135")),
        "135.128.169.10.in-addr.arpa"
    );
    // One question per name, each a PTR asking for a unicast answer.
    let query = mdns_query(&[reverse_name(ip("10.0.0.6")), SMB_SERVICE.into()]);
    assert_eq!(&query[4..6], &[0, 2]);
    assert!(query.ends_with(&[0, 0, 12, 0x80, 1]));
}

#[test]
fn broken_or_looping_answers_name_nothing() {
    let mut records = Records::default();
    records.read(&[0, 1, 2]);
    // A pointer to itself never ends: refused.
    let mut packet = vec![0, 0, 0x84, 0, 0, 0, 0, 1, 0, 0, 0, 0];
    packet.extend([0xC0, 12]);
    records.read(&packet);
    // A record longer than its packet.
    let mut cut = answer(&[record(&name("a.local"), 1, &[10, 0, 0, 1])]);
    cut.truncate(cut.len() - 2);
    records.read(&cut);
    assert!(records.smb_servers().is_empty() && records.names().is_empty());
    assert!(read_name(&[0xC0, 0], 0).is_none());
}

const WINDOWS_MATCH: &str = concat!(
    r#"<soap:Envelope><soap:Header><wsa:To>urn:anonymous</wsa:To></soap:Header><soap:Body>"#,
    r#"<wsd:ProbeMatches><wsd:ProbeMatch><wsa:EndpointReference>"#,
    r#"<wsa:Address>urn:uuid:12345678-aaaa-bbbb-cccc-0123456789ab</wsa:Address>"#,
    r#"</wsa:EndpointReference><wsd:Types>wsdp:Device pub:Computer</wsd:Types>"#,
    r#"<wsd:XAddrs>http://[fe80::1]:5357/12345678/ http://10.169.128.135:5357/12345678-aaaa/</wsd:XAddrs>"#,
    r#"</wsd:ProbeMatch></wsd:ProbeMatches></soap:Body></soap:Envelope>"#
);

/// Lot E-32: a Windows computer's answer gives where to ask its name; a printer's answer is
/// no file server; the metadata of another machine is never asked.
#[test]
fn a_wsd_match_is_a_computer_with_its_metadata() {
    let from = ip("10.169.128.135");
    let responder = wsd_responder(WINDOWS_MATCH.as_bytes(), from).expect("a computer");
    assert_eq!(
        responder,
        Responder {
            address: from,
            endpoint: Some("urn:uuid:12345678-aaaa-bbbb-cccc-0123456789ab".into()),
            metadata: Some((5357, "/12345678-aaaa/".into())),
        }
    );
    let printer = WINDOWS_MATCH.replace("pub:Computer", "wprt:PrintDeviceType");
    assert!(wsd_responder(printer.as_bytes(), from).is_none());
    assert!(wsd_responder(b"<Probe/>", from).is_none());
    // XAddrs that point elsewhere: the computer stays, its metadata is not asked.
    let elsewhere =
        wsd_responder(WINDOWS_MATCH.as_bytes(), ip("10.169.128.83")).expect("a computer");
    assert_eq!(elsewhere.metadata, None);
    assert_eq!(
        metadata_place("http://10.0.0.1/x", ip("10.0.0.1")),
        Some((80, "/x".into()))
    );
    assert_eq!(metadata_place("https://10.0.0.1/x", ip("10.0.0.1")), None);
    assert_eq!(
        metadata_place("http://10.0.0.1:80/a b", ip("10.0.0.1")),
        None
    );
    // The question names the endpoint, escaped, and its own address.
    let request = wsd_get_request(
        &Responder {
            endpoint: Some("urn:a&b".into()),
            ..responder.clone()
        },
        5357,
        "/12345678-aaaa/",
    );
    assert!(request.starts_with("POST /12345678-aaaa/ HTTP/1.1\r\nHost: 10.169.128.135:5357\r\n"));
    assert!(request.contains("<wsa:To>urn:a&amp;b</wsa:To>"));
    assert!(request.contains("transfer/Get"));
    assert!(wsd_probe().contains("wsdp:Device"));
}

#[test]
fn wsd_metadata_gives_the_computer_name() {
    let metadata = concat!(
        "HTTP/1.1 200 \r\nContent-Type: application/soap+xml\r\n\r\n",
        "<soap:Envelope><soap:Body><wsx:Metadata><wsdp:ThisModel>",
        "<wsdp:Manufacturer>Microsoft Corporation</wsdp:Manufacturer></wsdp:ThisModel>",
        "<wsdp:Relationship><wsdp:Host><pub:Types>pub:Computer</pub:Types>",
        "<pub:Computer>PC-COMPTA/Domain:cabinet.local</pub:Computer>",
        "</wsdp:Host></wsdp:Relationship></wsx:Metadata></soap:Body></soap:Envelope>"
    );
    assert_eq!(computer_name(metadata).as_deref(), Some("PC-COMPTA"));
    assert_eq!(
        computer_name("<pub:Computer>Bureau &amp; co/Workgroup:WORKGROUP</pub:Computer>")
            .as_deref(),
        Some("Bureau & co")
    );
    assert_eq!(
        computer_name("<pub:Computer>/Workgroup:X</pub:Computer>"),
        None
    );
    assert_eq!(computer_name("<pub:Types>pub:Computer</pub:Types>"), None);
}

/// A node status answer, as Windows sends it: the workstation name, the group, the server.
fn nbstat_answer(names: &[(&str, u8, bool)]) -> Vec<u8> {
    let request = nbstat_request(7);
    let mut packet = vec![0, 7, 0x84, 0, 0, 0, 0, 1, 0, 0, 0, 0];
    packet.extend(&request[12..request.len() - 4]);
    packet.extend([0, 0x21, 0, 1, 0, 0, 0, 0]);
    let mut data = vec![names.len() as u8];
    for (name, suffix, group) in names {
        let mut padded = format!("{name:<15}").into_bytes();
        padded.truncate(15);
        data.extend(padded);
        data.push(*suffix);
        data.extend([if *group { 0x84 } else { 0x04 }, 0]);
    }
    data.extend([0; 46]);
    packet.extend((data.len() as u16).to_be_bytes());
    packet.extend(data);
    packet
}

#[test]
fn a_netbios_node_status_gives_the_machine_name() {
    let request = nbstat_request(3);
    assert_eq!(&request[..2], &[0, 3]);
    // `*` is C, K; the zeros are A, A.
    assert_eq!(&request[13..17], b"CKAA");
    assert!(request.ends_with(&[0, 0, 0x21, 0, 1]));
    let packet = nbstat_answer(&[
        ("WORKGROUP", 0, true),
        ("PC-ACCUEIL", 0, false),
        ("PC-ACCUEIL", 0x20, false),
    ]);
    assert_eq!(nbstat_name(&packet).as_deref(), Some("PC-ACCUEIL"));
    assert_eq!(nbstat_name(&nbstat_answer(&[("WORKGROUP", 0, true)])), None);
    assert_eq!(nbstat_name(&packet[..20]), None);
}

#[test]
fn an_address_is_no_name() {
    let address = ip("10.169.128.135");
    assert_eq!(plausible("10-169-128-135", address), None);
    assert_eq!(plausible("ip-10-169-128-135", address), None);
    assert_eq!(plausible("10.169.128.135", address), None);
    assert_eq!(plausible("  ", address), None);
    assert_eq!(plausible("pc-128", address).as_deref(), Some("pc-128"));
    assert_eq!(
        plausible("Disque\nmalin", address).as_deref(),
        Some("Disque␊malin")
    );
    assert_eq!(
        host_label("pc-ada.corp.example.").as_deref(),
        Some("pc-ada")
    );
    let odd = server("Disque\nmalin", "nas.local./x y");
    assert_eq!(
        (odd.name.as_str(), odd.host.as_str()),
        ("Disque␊malin", "nas.local.xy")
    );
}

/// The tests' network: fixed answers, and what was asked.
#[derive(Default)]
struct Fake {
    sharing: BTreeSet<Ipv4Addr>,
    mdns: BTreeMap<Ipv4Addr, String>,
    wsd: BTreeMap<Ipv4Addr, String>,
    netbios: BTreeMap<Ipv4Addr, String>,
    rdns: BTreeMap<Ipv4Addr, String>,
    asked: RefCell<Vec<(&'static str, Vec<Ipv4Addr>)>>,
}

impl Fake {
    fn answer(
        &self,
        way: &'static str,
        addresses: &[Ipv4Addr],
        names: &BTreeMap<Ipv4Addr, String>,
    ) -> BTreeMap<Ipv4Addr, String> {
        self.asked.borrow_mut().push((way, addresses.to_vec()));
        names
            .iter()
            .filter(|(a, _)| addresses.contains(a))
            .map(|(a, n)| (*a, n.clone()))
            .collect()
    }

    fn asked(&self, way: &str) -> Vec<Ipv4Addr> {
        self.asked
            .borrow()
            .iter()
            .filter(|(w, _)| *w == way)
            .flat_map(|(_, a)| a.clone())
            .collect()
    }
}

impl Lookups for Fake {
    fn sharing(&self, addresses: &[Ipv4Addr]) -> BTreeSet<Ipv4Addr> {
        addresses
            .iter()
            .filter(|a| self.sharing.contains(a))
            .copied()
            .collect()
    }
    fn mdns_reverse(&self, addresses: &[Ipv4Addr]) -> BTreeMap<Ipv4Addr, String> {
        self.answer("mdns", addresses, &self.mdns)
    }
    fn wsd_names(&self, responders: &[&Responder]) -> BTreeMap<Ipv4Addr, String> {
        let addresses: Vec<Ipv4Addr> = responders.iter().map(|r| r.address).collect();
        self.answer("wsd", &addresses, &self.wsd)
    }
    fn netbios(&self, addresses: &[Ipv4Addr]) -> BTreeMap<Ipv4Addr, String> {
        self.answer("netbios", addresses, &self.netbios)
    }
    fn reverse_dns(&self, addresses: &[Ipv4Addr]) -> BTreeMap<Ipv4Addr, String> {
        self.answer("rdns", addresses, &self.rdns)
    }
}

fn responder(address: &str) -> Responder {
    Responder {
        address: ip(address),
        endpoint: None,
        metadata: None,
    }
}

fn map(pairs: &[(&str, &str)]) -> BTreeMap<Ipv4Addr, String> {
    pairs
        .iter()
        .map(|(a, n)| (ip(a), (*n).to_owned()))
        .collect()
}

/// Lot E-32: each machine takes the best name that answers (mDNS, WS-Discovery, NetBIOS,
/// reverse DNS), later ways are asked only for those still nameless, and the address stays only
/// when nothing answers. Machines that share nothing are left out.
#[test]
fn names_are_taken_best_first_and_machines_without_shares_left_out() {
    let all = [
        "10.0.0.1", "10.0.0.2", "10.0.0.3", "10.0.0.4", "10.0.0.5", "10.0.0.9",
    ];
    let responders: Vec<Responder> = all.iter().map(|a| responder(a)).collect();
    let fake = Fake {
        sharing: all[..5].iter().map(|a| ip(a)).collect(),
        mdns: map(&[("10.0.0.2", "salon")]),
        wsd: map(&[("10.0.0.2", "SALON-WSD"), ("10.0.0.3", "PC-COMPTA")]),
        netbios: map(&[
            ("10.0.0.3", "COMPTA-NB"),
            ("10.0.0.4", "PC-ACCUEIL"),
            ("10.0.0.9", "TV"),
        ]),
        rdns: map(&[
            ("10.0.0.4", "accueil"),
            ("10.0.0.5", "10-0-0-5"),
            ("10.0.0.1", "srv-fichiers"),
        ]),
        ..Fake::default()
    };
    let mdns = map(&[("10.0.0.1", "10-0-0-1")]);
    let mut names = Names::default();
    let now = Instant::now();
    let mut servers = resolve(&responders, &mdns, &mut names, &fake, now);
    sort(&mut servers);
    let shown: Vec<(&str, Option<String>)> = servers
        .iter()
        .map(|s| (s.name.as_str(), s.address_hint()))
        .collect();
    assert_eq!(
        shown,
        [
            ("PC-ACCUEIL", Some("10.0.0.4".into())),
            ("PC-COMPTA", Some("10.0.0.3".into())),
            ("salon", Some("10.0.0.2".into())),
            ("srv-fichiers", Some("10.0.0.1".into())),
            ("10.0.0.5", None),
        ]
    );
    assert!(servers.iter().all(|s| s.kind == Kind::Computer
        && s.host == s.address.map(|a| a.to_string()).unwrap_or_default()));
    // The TV shares nothing: never asked its name.
    assert!(!fake.asked("netbios").contains(&ip("10.0.0.9")));
    // NetBIOS is not asked for those WS-Discovery named, reverse DNS only for the rest.
    assert_eq!(
        fake.asked("netbios"),
        [ip("10.0.0.1"), ip("10.0.0.4"), ip("10.0.0.5")]
    );
    assert_eq!(fake.asked("rdns"), [ip("10.0.0.1"), ip("10.0.0.5")]);
    // The next round asks nothing: the names, and the lack of one, are kept.
    fake.asked.borrow_mut().clear();
    let again = resolve(
        &responders,
        &BTreeMap::new(),
        &mut names,
        &fake,
        now + REDISCOVER,
    );
    assert_eq!(again.len(), 5);
    assert!(fake.asked.borrow().is_empty());
    // A missing name is asked again sooner than a name found.
    let later = now + NO_NAME_KEPT + Duration::from_secs(1);
    resolve(&responders, &BTreeMap::new(), &mut names, &fake, later);
    assert_eq!(fake.asked("mdns"), [ip("10.0.0.5")]);
    assert!(resolve(&[], &mdns, &mut names, &fake, now).is_empty());
}

#[test]
fn servers_are_sorted_named_first_then_by_address() {
    let by_address = |a: &str| Server {
        name: a.into(),
        host: a.into(),
        address: Some(ip(a)),
        kind: Kind::Computer,
        ..Server::default()
    };
    let named = |n: &str| Server {
        name: n.into(),
        host: format!("{n}.local"),
        ..Server::default()
    };
    let mut servers = vec![
        by_address("10.169.128.135"),
        named("zeta"),
        by_address("10.169.128.83"),
        named("Alpha"),
        named("beta"),
    ];
    sort(&mut servers);
    let order: Vec<&str> = servers.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        order,
        ["Alpha", "beta", "zeta", "10.169.128.83", "10.169.128.135"]
    );
}

#[test]
fn names_kept_are_bounded() {
    let mut names = Names::default();
    let now = Instant::now();
    for i in 0..(MAX_KEPT as u32 + 10) {
        names.keep(Ipv4Addr::from(0x0A00_0000 + i), None, now);
    }
    assert_eq!(names.0.len(), MAX_KEPT);
    // Once they expired, room is made.
    let later = now + NO_NAME_KEPT + Duration::from_secs(1);
    names.keep(ip("192.168.0.1"), Some("x".into()), later);
    assert_eq!(names.0.len(), 1);
    assert_eq!(names.get(ip("192.168.0.1"), later), Some(Some("x".into())));
    assert_eq!(names.get(ip("192.168.0.2"), later), None);
}

/// Lot E-35: SFTP and SSH services mark the SMB machine that announces them, with their port,
/// and list the machines that share only over SFTP.
#[test]
fn sftp_services_mark_or_add_their_machines() {
    let srv_port = |host: &str, port: u16| {
        let mut data = vec![0, 0, 0, 0];
        data.extend(port.to_be_bytes());
        data.extend(name(host));
        data
    };
    let mut records = Records::default();
    records.read(&answer(&[
        record(&name("_smb._tcp.local"), 12, &name("NAS._smb._tcp.local")),
        record(&name("NAS._smb._tcp.local"), 33, &srv("nas.local")),
        record(
            &name("_sftp-ssh._tcp.local"),
            12,
            &name("NAS._sftp-ssh._tcp.local"),
        ),
        record(
            &name("NAS._sftp-ssh._tcp.local"),
            33,
            &srv_port("nas.local", 22),
        ),
        record(&name("_ssh._tcp.local"), 12, &name("pi._ssh._tcp.local")),
        record(&name("pi._ssh._tcp.local"), 33, &srv_port("pi.local", 2222)),
        record(&name("pi.local"), 1, &[10, 0, 0, 7]),
        // The same machine by its two services: once.
        record(
            &name("_sftp-ssh._tcp.local"),
            12,
            &name("pi._sftp-ssh._tcp.local"),
        ),
        record(
            &name("pi._sftp-ssh._tcp.local"),
            33,
            &srv_port("pi.local", 2222),
        ),
    ]));
    let mut servers = records.smb_servers();
    // A WS-Discovery machine found by its address alone gets the SFTP of that address too.
    servers.push(Server {
        name: "PC-ADA".into(),
        host: "10.0.0.9".into(),
        address: Some(ip("10.0.0.9")),
        ..Server::default()
    });
    let mut sftp = records.sftp_servers();
    assert_eq!(sftp.len(), 2);
    sftp.push(Server {
        name: "pc-ada".into(),
        host: "pc-ada.local".into(),
        address: Some(ip("10.0.0.9")),
        sftp: Some(22),
        sftp_only: true,
        ..Server::default()
    });
    add_sftp(&mut servers, sftp);
    let seen: Vec<(&str, Option<u16>, bool)> = servers
        .iter()
        .map(|s| (s.host.as_str(), s.sftp, s.sftp_only))
        .collect();
    assert_eq!(
        seen,
        [
            ("nas.local", Some(22), false),
            ("10.0.0.9", Some(22), false),
            ("pi.local", Some(2222), true),
        ]
    );
    assert_eq!(
        servers[2].sftp_address().map(|a| a.uri()).as_deref(),
        Some("sftp://pi.local:2222/")
    );
    assert_eq!(
        servers[0].sftp_address().map(|a| a.uri()).as_deref(),
        Some("sftp://nas.local/")
    );
    assert_eq!(servers[1].uri(), "smb://10.0.0.9/");
}
