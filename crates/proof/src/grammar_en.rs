//! The English grammar rules.

use super::{Issue, IssueKind, ProofLang, space_runs, words};

/// Grammar issues in a paragraph of English text.
pub fn check_grammar(text: &str) -> Vec<Issue> {
    grammar_en(text, true)
}

/// The English rules; `capital_first` is whether the text's first word must start a sentence
/// with a capital (false for a list item, which may be a fragment).
pub(super) fn grammar_en(text: &str, capital_first: bool) -> Vec<Issue> {
    let mut v = Vec::new();
    let ws = words(text);
    for (k, pair) in ws.windows(2).enumerate() {
        let [(a0, b0), (a1, b1)] = pair else { continue };
        let (Some(w0), Some(w1), Some(gap)) = (text.get(*a0..*b0), text.get(*a1..*b1), text.get(*b0..*a1)) else { continue };
        if gap.trim().is_empty()
            && w0.eq_ignore_ascii_case(w1)
            && w0.chars().all(char::is_alphabetic)
            && !matches!(w0.to_lowercase().as_str(), "had" | "that" | "bye" | "so")
        {
            v.push(Issue {
                start: *a0,
                end: *b1,
                kind: IssueKind::Grammar,
                message: format!("Repeated word: \"{w1}\""),
                suggestions: vec![w0.to_string()],
                lang: ProofLang::En,
            });
        }
        if gap == " " && (w0 == "a" || w0 == "A") && w1.chars().next().is_some_and(|c| "aeiouAEIOU".contains(c)) && !starts_consonant_sound(w1) {
            v.push(Issue {
                start: *a0,
                end: *b0,
                kind: IssueKind::Grammar,
                message: "Use \"an\" before a vowel sound".into(),
                suggestions: vec![if w0 == "A" { "An" } else { "an" }.into()],
                lang: ProofLang::En,
            });
        }
        if gap == " "
            && (w0 == "an" || w0 == "An")
            && w1.chars().next().is_some_and(|c| c.is_alphabetic() && !"aeiouAEIOUhH".contains(c))
            && !w1.chars().all(char::is_uppercase)
        {
            v.push(Issue {
                start: *a0,
                end: *b0,
                kind: IssueKind::Grammar,
                message: "Use \"a\" before a consonant sound".into(),
                suggestions: vec![if w0 == "An" { "A" } else { "a" }.into()],
                lang: ProofLang::En,
            });
        }
        if gap == " " {
            // The word before the pronoun, when nothing but spaces parts them (same clause).
            let before = k
                .checked_sub(1)
                .and_then(|j| ws.get(j))
                .and_then(|&(pa, pb)| text.get(pb..*a0).filter(|between| between.trim().is_empty()).and_then(|_| text.get(pa..pb)));
            if let Some(fixed) = agreeing_verb(w0, w1, before) {
                v.push(Issue {
                    start: *a1,
                    end: *b1,
                    kind: IssueKind::Grammar,
                    message: "The verb doesn't agree with its subject".into(),
                    suggestions: vec![fixed],
                    lang: ProofLang::En,
                });
            }
            if matches!(w0.to_lowercase().as_str(), "could" | "would" | "should") && w1.eq_ignore_ascii_case("of") {
                v.push(Issue {
                    start: *a1,
                    end: *b1,
                    kind: IssueKind::Grammar,
                    message: "Use \"have\" here, not \"of\"".into(),
                    suggestions: vec![with_case_of(w1, "have")],
                    lang: ProofLang::En,
                });
            }
        }
    }
    // Space before punctuation; doubled spaces.
    for (i, _) in text.match_indices(" ,").chain(text.match_indices(" .")).chain(text.match_indices(" ;")) {
        if text.get(i + 2..).is_some_and(|r| r.starts_with('.') || r.starts_with(',')) {
            continue; // "..." or numbers like " .5"
        }
        v.push(Issue {
            start: i,
            end: i + 2,
            kind: IssueKind::Grammar,
            message: "Remove the space before the punctuation".into(),
            suggestions: vec![text.get(i + 1..i + 2).unwrap_or("").to_string()],
            lang: ProofLang::En,
        });
    }
    for run in space_runs(text) {
        v.push(Issue {
            start: run.start,
            end: run.end,
            kind: IssueKind::Grammar,
            message: "Extra space".into(),
            suggestions: vec![" ".into()],
            lang: ProofLang::En,
        });
    }
    // Sentence start capital.
    let mut after_end = capital_first;
    for (a, b) in &ws {
        let Some(w) = text.get(*a..*b) else { continue };
        if after_end && w.chars().next().is_some_and(char::is_lowercase) && w.chars().all(char::is_alphabetic) {
            let fixed: String = w.chars().next().map(|f| f.to_uppercase().chain(w.chars().skip(1)).collect()).unwrap_or_default();
            v.push(Issue {
                start: *a,
                end: *b,
                kind: IssueKind::Grammar,
                message: "Capitalize the first word of a sentence".into(),
                suggestions: vec![fixed],
                lang: ProofLang::En,
            });
        }
        let tail = text.get(*b..).unwrap_or("");
        let punctuation = tail.trim_start_matches(['"', '”', ')', '\'']);
        // Two or more dots are an ellipsis, not a full stop ending a sentence.
        // A Unicode ellipsis (U+2026) does not match sentence-ending punctuation either.
        after_end = matches!(punctuation.chars().next(), Some('.' | '!' | '?'))
            && !punctuation.starts_with("..")
            && punctuation.trim_start_matches(['.', '!', '?', '"', '”', ')']).starts_with(' ');
    }
    v.sort_by_key(|i| i.start);
    v
}

fn starts_consonant_sound(w: &str) -> bool {
    let l = w.to_lowercase();
    ["uni", "use", "usu", "eu", "one", "once", "ubiq", "uti", "ure", "uro"].iter().any(|p| l.starts_with(p))
}

/// Common verbs with their third-person singular present (`go`/`goes`). Left out: verbs whose
/// base form is also their past (`read`, `put`) or a preposition (`like`), and `need` and `dare`,
/// which can be modal (`he need not`).
const VERBS: &[(&str, &str)] = &[
    ("go", "goes"),
    ("want", "wants"),
    ("know", "knows"),
    ("think", "thinks"),
    ("say", "says"),
    ("make", "makes"),
    ("take", "takes"),
    ("come", "comes"),
    ("see", "sees"),
    ("get", "gets"),
    ("work", "works"),
    ("play", "plays"),
    ("live", "lives"),
    ("look", "looks"),
    ("seem", "seems"),
    ("feel", "feels"),
    ("try", "tries"),
    ("use", "uses"),
    ("love", "loves"),
    ("eat", "eats"),
    ("walk", "walks"),
    ("talk", "talks"),
    ("write", "writes"),
    ("give", "gives"),
    ("mean", "means"),
    ("keep", "keeps"),
    ("become", "becomes"),
    ("begin", "begins"),
    ("believe", "believes"),
    ("bring", "brings"),
    ("call", "calls"),
    ("find", "finds"),
    ("hope", "hopes"),
    ("leave", "leaves"),
    ("tell", "tells"),
    ("watch", "watches"),
];

/// Words after which a subject pronoun may take a bare verb or `were`: auxiliaries and modals
/// (`does he go`, `can't it work`), causative and perception verbs (`let it go`, `saw it run`),
/// and the subjunctive (`insist that he go`, `if it were`, `as it were`).
const BARE_VERB_AFTER: &[&str] = &[
    "do",
    "does",
    "did",
    "can",
    "could",
    "will",
    "would",
    "shall",
    "should",
    "may",
    "might",
    "must",
    "let",
    "lets",
    "letting",
    "make",
    "makes",
    "made",
    "making",
    "help",
    "helps",
    "helped",
    "helping",
    "have",
    "has",
    "had",
    "having",
    "see",
    "sees",
    "saw",
    "seen",
    "watch",
    "watches",
    "watched",
    "hear",
    "hears",
    "heard",
    "feel",
    "feels",
    "felt",
    "notice",
    "noticed",
    "if",
    "wish",
    "wished",
    "wishes",
    "that",
    "though",
    "unless",
    "lest",
    "as",
    "only",
    "whether",
    "insist",
    "insists",
    "insisted",
    "suggest",
    "suggests",
    "suggested",
    "demand",
    "demands",
    "demanded",
    "recommend",
    "recommends",
    "recommended",
    "request",
    "requested",
    "require",
    "requires",
    "required",
    "propose",
    "proposed",
    "urge",
    "urged",
    "ask",
    "asked",
];

/// Words after which `it` starts a clause (so it is the subject, not the object of a verb before
/// it: `the people who saw it have left`).
const CLAUSE_START: &[&str] =
    &["and", "but", "or", "so", "because", "when", "while", "then", "now", "since", "although", "where", "why", "how", "what", "once", "until"];

/// The present form `verb` takes after the subject pronoun `subject` when the two plainly
/// disagree (`he go`, `they was`, `I is`), else `None`. `before_word` is the word before the
/// pronoun in the same clause. `you` is left alone: it is also an object (`what I told you is true`).
fn agreeing_verb(subject: &str, verb: &str, before_word: Option<&str>) -> Option<String> {
    let v = verb.to_lowercase().replace('’', "'");
    let before = before_word.map(|b| b.to_lowercase().replace('’', "'"));
    let bare_allowed = before.as_deref().is_some_and(|b| b.ends_with("n't") || BARE_VERB_AFTER.contains(&b));
    let base_of = |v: &str| VERBS.iter().find(|(_, third)| *third == v).map(|(base, _)| *base);
    let fixed = match subject.to_lowercase().as_str() {
        "he" | "she" | "it" if !bare_allowed => {
            if subject.eq_ignore_ascii_case("it") && !before.as_deref().is_none_or(|b| CLAUSE_START.contains(&b)) {
                return None;
            }
            match v.as_str() {
                "are" => Some("is"),
                "were" => Some("was"),
                "have" => Some("has"),
                "do" => Some("does"),
                "don't" => Some("doesn't"),
                "aren't" => Some("isn't"),
                "weren't" => Some("wasn't"),
                "haven't" => Some("hasn't"),
                _ => VERBS.iter().find(|(base, _)| *base == v).map(|(_, third)| *third),
            }
        }
        // `I` after a capitalized word is often a numeral (`World War I`, `Type I`).
        "i" if subject == "I" && !before_word.is_some_and(|b| b.chars().next().is_some_and(char::is_uppercase)) => match v.as_str() {
            "is" | "are" => Some("am"),
            "has" => Some("have"),
            "does" => Some("do"),
            "doesn't" => Some("don't"),
            "were" if !bare_allowed => Some("was"),
            _ => base_of(&v),
        },
        "we" | "they" => match v.as_str() {
            "is" => Some("are"),
            "was" => Some("were"),
            "has" => Some("have"),
            "does" => Some("do"),
            "doesn't" => Some("don't"),
            "isn't" => Some("aren't"),
            "wasn't" => Some("weren't"),
            "hasn't" => Some("haven't"),
            _ => base_of(&v),
        },
        _ => None,
    }?;
    let fixed = if verb.contains('’') { fixed.replace('\'', "’") } else { fixed.to_string() };
    Some(with_case_of(verb, &fixed))
}

/// `word` written in the case of `like` (`Go` → `Goes`, `GO` → `GOES`).
fn with_case_of(like: &str, word: &str) -> String {
    let mut chars = like.chars();
    if like.chars().count() > 1 && like.chars().all(|c| !c.is_lowercase()) {
        return word.to_uppercase();
    }
    if chars.next().is_some_and(char::is_uppercase) {
        let mut w = word.chars();
        return w.next().map(|f| f.to_uppercase().chain(w).collect()).unwrap_or_default();
    }
    word.to_string()
}
