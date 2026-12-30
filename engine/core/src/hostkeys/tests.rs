use super::*;

fn probe_of(fingerprint: &str) -> Probe {
    Probe {
        key: crate::ssh::ServerKey {
            fingerprint: fingerprint.into(),
            key_type: "Ed25519".into(),
            algorithm: "ssh-ed25519".into(),
        },
        openssh: "ssh-ed25519 AAAA".into(),
        negotiated: crate::ssh::Negotiated {
            host_key: "ssh-ed25519".into(),
            ..Default::default()
        },
    }
}

fn server_with(expected: Option<&str>) -> Server {
    Server {
        id: [1; 16],
        label: "web-1".into(),
        host: "203.0.113.10".into(),
        port: 22,
        deploy_user: "veltrix".into(),
        admin_user: Some("ubuntu".into()),
        expected_fingerprint: expected.map(str::to_owned),
    }
}

fn pinned_key(fingerprint: &str) -> Pinned {
    Pinned {
        id: [2; 16],
        key_type: "Ed25519".into(),
        fingerprint: fingerprint.into(),
        public_key: "ssh-ed25519 AAAA".into(),
        trusted_at: "2026-12-01T00:00:00.000Z".into(),
        superseded_at: None,
    }
}

#[test]
fn presented_keys_against_pinned_and_expected() {
    let p = probe_of("SHA256:abc");
    assert_eq!(check(&server_with(None), None, &p).unwrap(), State::Unknown);
    assert_eq!(
        check(&server_with(None), Some(&pinned_key("SHA256:abc")), &p).unwrap(),
        State::Pinned
    );
    assert_eq!(
        check(&server_with(None), Some(&pinned_key("SHA256:old")), &p).unwrap(),
        State::Changed
    );
    // An expected fingerprint, with or without the prefix and padding, as consoles show it.
    assert_eq!(
        check(&server_with(Some("abc=")), None, &p).unwrap(),
        State::Expected
    );
    assert_eq!(
        check(&server_with(Some("SHA256:abc")), None, &p).unwrap(),
        State::Expected
    );
    let e = check(&server_with(Some("SHA256:xyz")), None, &p).unwrap_err();
    assert_eq!(e.data["code"], "SSH_HOSTKEY_MISMATCH");
    assert_eq!(e.data["details"]["expected"], "SHA256:xyz");
    // Once a key is pinned, the pinned key decides.
    assert_eq!(
        check(
            &server_with(Some("SHA256:xyz")),
            Some(&pinned_key("SHA256:abc")),
            &p
        )
        .unwrap(),
        State::Pinned
    );
}

#[test]
fn the_dialog_shows_type_fingerprint_and_algorithm_and_warns() {
    let p = probe_of("SHA256:abc");
    let text = dialog(&server_with(None), &p, None, &[]);
    assert!(
        text.starts_with("Trust the host key of web-1 (203.0.113.10:22)?"),
        "{text}"
    );
    for line in [
        "Key type: Ed25519",
        "Fingerprint: SHA256:abc",
        "Signature algorithm: ssh-ed25519",
    ] {
        assert!(text.contains(line), "{text}");
    }
    assert!(!text.contains("REPLACES") && !text.contains("Warning"));
    let text = dialog(
        &server_with(None),
        &p,
        Some(&pinned_key("SHA256:old")),
        &[([3; 16], "web-2".into())],
    );
    assert!(
        text.contains(
            "This REPLACES the key trusted on 2026-12-01T00:00:00.000Z (Ed25519 SHA256:old)"
        ),
        "{text}"
    );
    assert!(
        text.contains("Warning: web-2 already uses this key."),
        "{text}"
    );
}
