use digi_core::{
    device::{Device, PortRef, DN2, TONVERK},
    Project, Session,
};
fn port(id: &str, name: &str) -> PortRef {
    PortRef {
        id: id.into(),
        name: name.into(),
    }
}

#[test]
fn tonverk_named_ports_bind_without_fabricating_identity_and_reopen() {
    let mut session = Session::default();
    let id = session
        .connect_tonverk_ports(
            port("tv-in", "Elektron Tonverk"),
            port("tv-out", "Elektron Tonverk"),
        )
        .unwrap();
    let device = session.device(id).unwrap();
    assert_eq!(device.model.key, "TV");
    assert!(device.io.build.is_none() && device.io.version.is_none());
    assert!(!device.io.takes_clock);
    assert!(!device.model.can_fetch_patterns());
    assert!(!device.model.can_send_patterns());
    assert!(!device.model.preset_load.loads());
    assert!(device.model.spec().is_none());
    let pattern = device.pattern(0).unwrap();
    assert_eq!(pattern.num_tracks(), 16);
    assert_eq!(device.model.note_tracks, 8);
    assert_eq!(pattern.track(8).unwrap().name, "Bus 9");
    assert_eq!(pattern.track(12).unwrap().name, "Send 13");
    assert_eq!(pattern.track(15).unwrap().name, "Mix 16");
    for track in 0..8 {
        assert_eq!(pattern.track(track).unwrap().channel, track as u8);
    }
    let project = Project::new(session);
    assert_eq!(
        Project::from_json(&project.to_json().unwrap()).unwrap(),
        project
    );
}

#[test]
fn tonverk_connection_reuses_only_an_unbound_row_and_never_steals_ports() {
    let mut session = Session::default();
    let id = session.add_device(Device::new("My Tonverk", &TONVERK, 16));
    session.device_mut(id).unwrap().io.takes_clock = true; // user's explicit setting survives binding
    let input = port("tv-in", "Elektron Tonverk");
    let output = port("tv-out", "Elektron Tonverk");
    assert_eq!(
        session
            .connect_tonverk_ports(input.clone(), output.clone())
            .unwrap(),
        id
    );
    assert!(session.device(id).unwrap().io.takes_clock);
    let before = session.clone();
    assert!(session
        .connect_tonverk_ports(input.clone(), output.clone())
        .is_err());
    assert_eq!(session, before);
    let mut other = Session::default();
    let dn = other.add_device(Device::new("DN2", &DN2, 16));
    other.device_mut(dn).unwrap().io.output = Some(output.clone());
    let before = other.clone();
    assert!(other.connect_tonverk_ports(input, output).is_err());
    assert_eq!(other, before);
    assert!(other
        .connect_tonverk_ports(port("x", "Tonverk"), port("y", "Digitone II"))
        .is_err());
}
