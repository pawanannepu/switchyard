//! `err = %sy_log::chain(&e)`: an error and every `source()`, joined by `: `.

use std::error::Error;
use std::fmt;

/// Prints an error and each of its causes in order, joined by `: `.
#[derive(Clone, Copy)]
pub struct Chain<'a>(&'a (dyn Error + 'static));

/// Wrap an error so it logs with its whole cause chain (spec 0005, AC-7).
///
/// For an `anyhow::Error`, pass `e.as_ref()`.
pub fn chain<'a>(e: &'a (dyn Error + 'static)) -> Chain<'a> {
    Chain(e)
}

impl fmt::Display for Chain<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut next: Option<&dyn Error> = Some(self.0);
        let mut first = true;
        while let Some(e) = next {
            if !first {
                f.write_str(": ")?;
            }
            write!(f, "{e}")?;
            first = false;
            next = e.source();
        }
        Ok(())
    }
}

impl fmt::Debug for Chain<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct E(&'static str, Option<Box<E>>);
    impl fmt::Display for E {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(self.0)
        }
    }
    impl Error for E {
        fn source(&self) -> Option<&(dyn Error + 'static)> {
            self.1.as_deref().map(|e| e as _)
        }
    }

    #[test]
    fn chain_should_join_every_source_in_order() {
        let e = E(
            "outer",
            Some(Box::new(E("middle", Some(Box::new(E("inner", None)))))),
        );
        assert_eq!(chain(&e).to_string(), "outer: middle: inner");
    }

    #[test]
    fn chain_of_one_error_should_print_just_it() {
        assert_eq!(chain(&E("only", None)).to_string(), "only");
    }
}
