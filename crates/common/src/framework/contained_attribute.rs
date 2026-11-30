//! `ContainedAttribute`, ported from spider6 `framework.ContainedAttribute`
//! (batch 4 of the rust-port effort).
//!
//! Marks something that lives inside a named container (a database table).
//! In the source this is the base class of `database.DBField`; ticket 07
//! will embed it into the concrete field types. Here it stands alone as the
//! carrier of the `container_name`.

/// Something inside a named container. Mirrors `abstract class ContainedAttribute`.
#[derive(Debug, Clone, Default)]
pub struct ContainedAttribute {
    container_name: Option<String>,
}

impl ContainedAttribute {
    /// New, unattached attribute. Mirrors the default `containerName = None`.
    pub fn new() -> Self {
        Self {
            container_name: None,
        }
    }

    /// The container name, if attached. Mirrors `containerName`.
    pub fn container_name(&self) -> Option<&str> {
        self.container_name.as_deref()
    }

    /// Attach to a named container. Mirrors `attachTo(cname)` (returns self for
    /// chaining).
    pub fn attach_to(&mut self, cname: &str) -> &mut Self {
        self.container_name = Some(cname.to_string());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_unattached() {
        let c = ContainedAttribute::new();
        assert_eq!(c.container_name(), None);
    }

    #[test]
    fn attach_sets_container() {
        let mut c = ContainedAttribute::new();
        c.attach_to("shops");
        assert_eq!(c.container_name(), Some("shops"));
    }
}
