//! A browse command as Specular reads it before agent-browser runs it:
//! the verb, the `@eN` ref, and whether it changes the page.

use crate::args::VALUE_FLAGS;

/// The verbs that change a page, and so get a staleness check and the
/// address after.
const MUTATIONS: &[&str] = &["click", "fill", "type", "select"];

/// The locators `find` takes before its value and action.
const FIND_LOCATORS: &[&str] = &[
    "role",
    "text",
    "label",
    "placeholder",
    "alt",
    "title",
    "testid",
    "first",
    "last",
];

/// `find` actions that are a click.
const CLICK_LIKE: &[&str] = &["check", "uncheck", "dblclick", "tap"];

/// The verbs that would take the browser or the page's address away from
/// Specular, and what to use instead.
pub(crate) fn blocked(verb: &str) -> Option<&'static str> {
    const PAGES_IN_PLACE: &str =
        "pages are driven in place: `specular add page <url>` then `specular snapshot -f PAGE_ID`.";
    const LIFECYCLE: &str =
        "Specular owns browser lifecycle; to remove a page use `specular delete <id>`.";
    const BUNDLED: &str = "the agent-browser driver is bundled with Specular.";
    Some(match verb {
        "launch" | "connect" => PAGES_IN_PLACE,
        "close" | "quit" => LIFECYCLE,
        "install" | "upgrade" => BUNDLED,
        "open" => {
            "a CDP-driven navigation doesn't update the page entity's URL in the workspace; use \
             `specular update PAGE_ID --url <url>` instead."
        }
        _ => return None,
    })
}

/// Whether `word` is a snapshot ref such as `@e12`.
pub(crate) fn is_ref(word: &str) -> bool {
    word.strip_prefix("@e")
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// A command split into what Specular needs from it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Parsed {
    /// The words as agent-browser gets them.
    pub(crate) argv: Vec<String>,
    /// The first word that is not a flag.
    pub(crate) verb: Option<String>,
    /// The first `@eN` after the verb.
    pub(crate) target_ref: Option<String>,
    /// The words after the verb that are not flags or their values, with
    /// every word after `--`.
    pub(crate) positionals: Vec<String>,
}

impl Parsed {
    /// Reads `argv`.
    pub(crate) fn new(argv: Vec<String>) -> Self {
        let mut parsed = Self::default();
        let mut at = 0;
        let mut literal = false;
        while let Some(word) = argv.get(at) {
            if !literal && VALUE_FLAGS.contains(&word.as_str()) {
                at += 2;
                continue;
            }
            at += 1;
            if !literal && word == "--" {
                literal = true;
                continue;
            }
            if !literal && word.starts_with('-') {
                continue;
            }
            if parsed.verb.is_none() {
                parsed.verb = Some(word.clone());
                continue;
            }
            if !literal && parsed.target_ref.is_none() && is_ref(word) {
                parsed.target_ref = Some(word.clone());
            }
            parsed.positionals.push(word.clone());
        }
        parsed.argv = argv;
        parsed
    }

    fn nth(&self, index: usize) -> Option<&str> {
        self.positionals.get(index).map(String::as_str)
    }

    /// The verb as it acts: `find text "Go" click` is a click.
    pub(crate) fn effective(&self) -> Option<&str> {
        let verb = self.verb.as_deref()?;
        if verb != "find" {
            return Some(verb);
        }
        let action = match self.nth(0) {
            Some("nth") => self.nth(3),
            Some(locator) if FIND_LOCATORS.contains(&locator) => self.nth(2),
            _ => None,
        };
        Some(match action {
            Some(action) if MUTATIONS.contains(&action) => action,
            Some(action) if CLICK_LIKE.contains(&action) => "click",
            _ => "find",
        })
    }

    /// The mutation this command makes, if any.
    pub(crate) fn mutation(&self) -> Option<&str> {
        self.effective().filter(|verb| MUTATIONS.contains(verb))
    }
}
