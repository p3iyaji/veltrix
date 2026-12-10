use super::*;

fn vars(list: &[(&'static str, Var)]) -> Vars {
    list.iter().cloned().collect()
}

#[test]
fn placeholders_and_blocks_are_filled_in() {
    let v = vars(&[
        ("name", Var::Text("app".into())),
        ("list", Var::List(vec!["a".into(), "b".into()])),
        ("on", Var::Flag(true)),
        ("off", Var::Flag(false)),
        ("empty", Var::Text(String::new())),
    ]);
    let t = "x {{name}} {{list}}\n{{#if on}}\nshown\n{{else}}\nhidden\n{{/if}}\n{{#if off}}\nhidden\n{{else}}\nelse shown\n{{/if}}\ninline {{#if empty}}no{{else}}yes{{/if}}.\n";
    assert_eq!(
        render(t, &v).unwrap(),
        "x app a b\nshown\nelse shown\ninline yes.\n"
    );
}

#[test]
fn blocks_nest_and_hidden_ones_stay_hidden() {
    let v = vars(&[("a", Var::Flag(false)), ("b", Var::Flag(true))]);
    let t = "{{#if a}}\n{{#if b}}\ninner\n{{else}}\nnot\n{{/if}}\n{{else}}\nouter else\n{{/if}}\n";
    assert_eq!(render(t, &v).unwrap(), "outer else\n");
}

#[test]
fn template_mistakes_are_errors() {
    let v = vars(&[("f", Var::Flag(true))]);
    for (t, what) in [
        ("{{missing}}", "no value"),
        ("{{#if missing}}x{{/if}}", "no value"),
        ("{{#if f}}open", "isn't closed"),
        ("{{/if}}", "without"),
        ("{{else}}", "outside"),
        ("{{f}}", "is a flag"),
        ("{{Bad Tag}}", "unknown tag"),
        ("{{unclosed", "isn't closed"),
    ] {
        let e = render(t, &v).unwrap_err();
        assert!(e.contains(what), "{t}: {e}");
    }
}

#[test]
fn values_go_in_as_they_are() {
    // The renderer doesn't interpret values: the template modules check them first.
    let v = vars(&[("x", Var::Text("{{y}}".into()))]);
    assert_eq!(render("[{{x}}]", &v).unwrap(), "[{{y}}]");
}

#[test]
fn catalogue_images_are_pinned_by_digest() {
    let images: Value = serde_json::from_str(include_str!(
        "../../../../schemas/catalogue/v1/examples/bundle/images.json"
    ))
    .unwrap();
    let i = Image::from_catalogue(&images, "catalogue:composer-2").unwrap();
    assert_eq!(
        i.reference,
        "docker.io/library/composer:2.8.12@sha256:6949e9c3ff1f49d9530244ab93a0987fbfbe67ff86de65587777a4eb91cc2bae"
    );
    assert!(i.valid());
    assert!(Image::from_catalogue(&images, "catalogue:nope").is_none());
    for bad in [
        "docker.io/library/php:8.4",
        "docker.io/library/php@sha256:abc",
        "php; rm -rf /@sha256:6949e9c3ff1f49d9530244ab93a0987fbfbe67ff86de65587777a4eb91cc2bae",
        "@sha256:6949e9c3ff1f49d9530244ab93a0987fbfbe67ff86de65587777a4eb91cc2bae",
    ] {
        let i = Image {
            id: "catalogue:x".into(),
            reference: bad.into(),
        };
        assert!(!i.valid(), "{bad}");
    }
}
