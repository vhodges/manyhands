//! The identities the factory commits under, and the rule that tells them
//! from a person's.

/// The address domain of the factory's and the workers' commits. `.invalid`
/// never resolves (RFC 6761), so no person owns an address at it.
pub const FACTORY_DOMAIN: &str = "manyhands.invalid";

/// The address of every identity the factory commits under.
pub const FACTORY_EMAIL: &str = "noreply@manyhands.invalid";

/// The name the dispatcher commits under.
pub const DISPATCHER_NAME: &str = "Manyhands Factory";

/// A name and an address a factory commit is made under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FactoryIdentity {
    pub name: String,
    pub email: String,
}

impl FactoryIdentity {
    /// The identity of the worker called `name`.
    pub fn worker(name: &str) -> FactoryIdentity {
        FactoryIdentity {
            name: name.to_string(),
            email: FACTORY_EMAIL.to_string(),
        }
    }

    /// The dispatcher's identity.
    pub fn dispatcher() -> FactoryIdentity {
        FactoryIdentity::worker(DISPATCHER_NAME)
    }

    /// The identity as Git and ticket files write it: `Name <email>`.
    pub fn text(&self) -> String {
        format!("{} <{}>", self.name, self.email)
    }
}

/// Whether `email` is at the factory's domain: the text after its last `@`,
/// compared ASCII case-insensitively, is [`FACTORY_DOMAIN`].
pub fn is_factory_address(email: &str) -> bool {
    email
        .rsplit_once('@')
        .is_some_and(|(_, domain)| domain.eq_ignore_ascii_case(FACTORY_DOMAIN))
}
