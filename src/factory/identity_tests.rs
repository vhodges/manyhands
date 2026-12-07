use super::{FACTORY_EMAIL, FactoryIdentity, is_factory_address};

/// Which addresses are the factory's (never a person's), and how the
/// identities write themselves.
#[test]
fn factory_addresses_are_never_people() {
    let rows = [
        (FACTORY_EMAIL, true),
        ("noreply@manyhands.invalid", true),
        ("x@MANYHANDS.Invalid", true),
        ("ada@example.com", false),
        ("x@manyhands.invalid.example", false),
        ("x@sub.manyhands.invalid", false),
        ("manyhands.invalid", false),
    ];
    let mut wrong = Vec::new();
    for (email, expected) in rows {
        let actual = is_factory_address(email);
        if actual != expected {
            wrong.push(format!("{email:?}: {actual}, expected {expected}"));
        }
    }
    let texts = [
        (
            FactoryIdentity::worker("implementer-1").text(),
            "implementer-1 <noreply@manyhands.invalid>",
        ),
        (
            FactoryIdentity::dispatcher().text(),
            "Manyhands Factory <noreply@manyhands.invalid>",
        ),
    ];
    for (actual, expected) in texts {
        if actual != expected {
            wrong.push(format!("text {actual:?}, expected {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
