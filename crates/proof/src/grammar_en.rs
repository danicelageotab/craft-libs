//! The English grammar rules.

use std::borrow::Cow;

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
        }
    }
    phrase_rules(text, &ws, &mut v);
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
            v.push(Issue {
                start: *a,
                end: *b,
                kind: IssueKind::Grammar,
                message: CAPITALIZE.into(),
                suggestions: vec![capitalized(w)],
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
    without_overlaps(v)
}

const CAPITALIZE: &str = "Capitalize the first word of a sentence";

/// `w` with its first letter in capitals.
fn capitalized(w: &str) -> String {
    let mut chars = w.chars();
    chars.next().map(|f| f.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// The issues in text order with no two over the same text, so one fix never undoes another.
/// Where marks overlap the one starting first wins, the wider at the same start (`go go` before
/// its first `go`), else the rule that ran first. A word starting a sentence that another rule
/// marks gets that rule's mark alone, its fixes capitalized (`its a test` → `It's`).
fn without_overlaps(mut v: Vec<Issue>) -> Vec<Issue> {
    v.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
    let mut out: Vec<Issue> = Vec::with_capacity(v.len());
    for issue in v {
        if let Some(last) = out.last_mut()
            && issue.start < last.end
        {
            if issue.message == CAPITALIZE && issue.start == last.start {
                for s in &mut last.suggestions {
                    *s = capitalized(s);
                }
            }
            continue;
        }
        out.push(issue);
    }
    out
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

/// Words after which `I` is a numeral, not the pronoun (`section I`, `Part I`, `type I`).
const ROMAN_HEADWORDS: &[&str] = &[
    "section", "part", "chapter", "article", "appendix", "volume", "book", "act", "scene", "phase", "level", "tier", "type", "class", "grade",
    "stage", "schedule", "annex", "exhibit", "figure", "table", "step", "item", "title", "clause", "division", "category", "war",
];

/// The present form `verb` takes after the subject pronoun `subject` when the two plainly
/// disagree (`he go`, `they was`, `I is`), else `None`. `before_word` is the word before the
/// pronoun in the same clause. `you` is left alone: it is also an object (`what I told you is true`).
fn agreeing_verb(subject: &str, verb: &str, before_word: Option<&str>) -> Option<String> {
    // `IT work`: an initialism, unless the verb is in capitals too (`HE GO`).
    if subject.chars().count() > 1 && subject.chars().all(char::is_uppercase) && verb.chars().any(char::is_lowercase) {
        return None;
    }
    let v = verb.to_lowercase().replace('’', "'");
    let before = before_word.map(|b| b.to_lowercase().replace('’', "'"));
    let bare_allowed = before.as_deref().is_some_and(|b| b.ends_with("n't") || BARE_VERB_AFTER.contains(&b));
    // Compound subjects (`You and I are`, `John and she work`) take plural verbs, not singular.
    let compound = matches!(before.as_deref(), Some("and" | "or" | "nor"));
    let roman_i = (before_word.is_some_and(|b| b.chars().next().is_some_and(char::is_uppercase))
        && !before.as_deref().is_some_and(|b| CLAUSE_START.contains(&b) || SUBORDINATORS.contains(&b)))
        || before.as_deref().is_some_and(|b| ROMAN_HEADWORDS.contains(&b));
    let base_of = |v: &str| VERBS.iter().find(|(_, third)| *third == v).map(|(base, _)| *base);
    let fixed = match subject.to_lowercase().as_str() {
        "he" | "she" | "it" if !bare_allowed && !compound => {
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
        // `I` after a capitalized non-conjunction word is often a numeral (`World War I`, `Type I`),
        // but `When I` / `If I` at sentence start is the pronoun.
        "i" if subject == "I" && !compound && !roman_i => match v.as_str() {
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

/// The rules that read a phrase rather than a pair of words (GEOAPP-2030): agreement after
/// `one of`/`each of`/`a list of` (`one of the wheels on my cart were`), a simple past after
/// `have` (`has went`) or a participle without it (`I seen`), `brung`, an adjective describing
/// an action (`scanned them very quick`), words often confused (`its`/`it's`,
/// `their`/`they're`/`there`, `your`/`you're`, `than`/`then`, `affect`/`effect`,
/// `principle`/`principal`) and `of` for `have` after a modal (`could of`). Each stays quiet when
/// the words could be right. A rule can mark a word ahead of the one it starts from, which
/// another rule may mark too: [`without_overlaps`] keeps one.
fn phrase_rules(text: &str, ws: &[(usize, usize)], v: &mut Vec<Issue>) {
    let w = Words::new(text, ws);
    v.extend((0..ws.len()).filter_map(|i| {
        quantity_agreement(&w, i)
            .or_else(|| past_after_have(&w, i))
            .or_else(|| participle_without_have(&w, i))
            .or_else(|| nonstandard_past(&w, i))
            .or_else(|| adverb_for_action(&w, i))
            .or_else(|| confused_word(&w, i))
            .or_else(|| modal_of(&w, i))
    }));
}

/// A paragraph's words as [`phrase_rules`] reads them.
struct Words<'a> {
    text: &'a str,
    ws: &'a [(usize, usize)],
    /// Each word in lower case with `’` as `'` (borrowed when it already is).
    low: Vec<Cow<'a, str>>,
    /// Whether the text writes apostrophes curly (`’`), so fixes do too.
    curly: bool,
}

impl<'a> Words<'a> {
    fn new(text: &'a str, ws: &'a [(usize, usize)]) -> Self {
        let low = ws
            .iter()
            .map(|&(a, b)| {
                let w = text.get(a..b).unwrap_or("");
                if w.chars().any(|c| c.is_uppercase() || c == '’') { Cow::Owned(w.to_lowercase().replace('’', "'")) } else { Cow::Borrowed(w) }
            })
            .collect();
        Words { text, ws, low, curly: text.contains('’') }
    }

    /// Word `i` as written (`""` past the end).
    fn word(&self, i: usize) -> &'a str {
        self.ws.get(i).and_then(|&(a, b)| self.text.get(a..b)).unwrap_or("")
    }

    /// Word `i` in lower case (`""` past the end).
    fn low(&self, i: usize) -> &str {
        self.low.get(i).map_or("", |w| w)
    }

    fn is(&self, i: usize, set: &[&str]) -> bool {
        self.low.get(i).is_some_and(|w| set.contains(&w.as_ref()))
    }

    /// The text between words `i` and `i + 1`.
    fn gap(&self, i: usize) -> Option<&'a str> {
        let (&(_, b), &(a, _)) = (self.ws.get(i)?, self.ws.get(i + 1)?);
        self.text.get(b..a)
    }

    /// Whether words `i` and `i + 1` are parted by one space, so in one phrase.
    fn joined(&self, i: usize) -> bool {
        self.gap(i) == Some(" ")
    }

    /// `i + 1` when word `i + 1` is in word `i`'s phrase.
    fn step(&self, i: usize) -> Option<usize> {
        self.joined(i).then_some(i + 1)
    }

    /// The word before `i` in its phrase, in lower case (`""` when there is none).
    fn prev(&self, i: usize) -> &str {
        if i > 0 && self.joined(i - 1) { self.low(i - 1) } else { "" }
    }

    /// The word after `i` in its phrase, in lower case (`""` when there is none).
    fn next(&self, i: usize) -> &str {
        if self.joined(i) { self.low(i + 1) } else { "" }
    }

    /// Whether word `i` starts a clause: the paragraph's first word, after punctuation, or
    /// after a conjunction (`and`, `when`, `if`…).
    fn starts_clause(&self, i: usize) -> bool {
        i == 0 || !self.gap(i - 1).is_some_and(|g| g.trim().is_empty()) || self.is(i - 1, CLAUSE_START) || self.is(i - 1, SUBORDINATORS)
    }

    /// Whether word `i` ends a clause: punctuation or the end follows it, or a conjunction.
    fn ends_clause(&self, i: usize) -> bool {
        let Some(&(_, b)) = self.ws.get(i) else { return false };
        let rest = self.text.get(b..).unwrap_or("").trim_start();
        rest.is_empty()
            || rest.starts_with(['.', ',', ';', ':', '!', '?', ')', '"', '”'])
            || (self.joined(i) && (self.is(i + 1, CLAUSE_START) || self.is(i + 1, SUBORDINATORS)))
    }

    /// Whether word `i` is in capitals or starts with one past the start of a clause: a name
    /// (`had Drew`) or an initialism, not the word a rule looks for.
    fn is_name(&self, i: usize) -> bool {
        self.word(i).chars().next().is_some_and(char::is_uppercase) && !self.starts_clause(i)
    }

    /// A grammar issue on word `i` with `fixes`, each written in the word's case and
    /// apostrophes.
    fn issue<'f>(&self, i: usize, message: impl Into<String>, fixes: impl IntoIterator<Item = &'f str>) -> Option<Issue> {
        let &(start, end) = self.ws.get(i)?;
        let like = self.word(i);
        let curly = like.contains('’') || (!like.contains('\'') && self.curly);
        let suggestions = fixes.into_iter().map(|f| with_case_of(like, &if curly { f.replace('\'', "’") } else { f.to_string() })).collect();
        Some(Issue { start, end, kind: IssueKind::Grammar, message: message.into(), suggestions, lang: ProofLang::En })
    }
}

/// Words after which a clause starts besides [`CLAUSE_START`]'s.
const SUBORDINATORS: &[&str] = &["if", "after", "before", "unless", "though", "whether", "whenever"];

const SUBJECT_PRONOUNS: &[&str] = &["i", "you", "we", "they", "he", "she", "it"];

const DETERMINERS: &[&str] = &["the", "a", "an", "my", "your", "his", "her", "its", "our", "their", "this", "that", "these", "those"];

const PREPOSITIONS: &[&str] =
    &["on", "in", "at", "of", "for", "with", "from", "by", "under", "over", "near", "inside", "behind", "beside", "between", "among", "around"];

/// Nouns naming one thing made of several, whose verb is singular (`the list of defects is`).
const COLLECTIONS: &[&str] = &["list", "set", "box", "bag", "pile", "stack", "collection"];

/// A verb's form after a singular subject when it is the plural one.
fn singular_verb(verb: &str) -> Option<&'static str> {
    Some(match verb {
        "are" => "is",
        "were" => "was",
        "have" => "has",
        "do" => "does",
        "don't" => "doesn't",
        "aren't" => "isn't",
        "weren't" => "wasn't",
        "haven't" => "hasn't",
        _ => return None,
    })
}

/// Whether `w` (lower case) looks like a plural noun.
fn is_plural(w: &str) -> bool {
    matches!(w, "people" | "children" | "men" | "women" | "feet" | "teeth" | "mice")
        || (w.len() > 3 && w.ends_with('s') && !w.ends_with("ss") && !w.ends_with("us") && !w.ends_with("is") && !w.ends_with("'s"))
}

/// `one of the wheels on my cart were`, `each of them have`, `the list of defects are`: the verb
/// agrees with `one`, `each`, `either`, `neither` or the collection, not with the plural after
/// `of`. Read: the plural (after a determiner and at most one more word), up to two phrases such
/// as `on my cart`, then the verb, all in one phrase.
fn quantity_agreement(w: &Words, i: usize) -> Option<Issue> {
    let start = if w.is(i, &["one", "each", "either", "neither"]) {
        if matches!(w.prev(i), "only" | "just") { i - 1 } else { i }
    } else if w.is(i, COLLECTIONS) && DETERMINERS.contains(&w.prev(i)) {
        i - 1
    } else {
        return None;
    };
    // Only when this phrase starts the subject, not inside a preposition (`the wheels on one of
    // the cars are`), after a verb (`people who know one of the managers are`), or after `and`
    // (`John and one of his friends are`).
    let subject_start = (w.starts_clause(start) && !matches!(w.prev(start), "and" | "or" | "nor")) || w.prev(start) == "that";
    if !subject_start || w.next(i) != "of" {
        return None;
    }
    let mut j = w.step(i + 1)?;
    if w.is(j, &["them", "us", "you", "these", "those"]) {
        j = w.step(j)?;
    } else {
        if w.is(j, DETERMINERS) {
            j = w.step(j)?;
        }
        if !is_plural(w.low(j)) {
            j = w.step(j)?;
        }
        if !is_plural(w.low(j)) {
            return None;
        }
        j = w.step(j)?;
    }
    for _ in 0..2 {
        if !w.is(j, PREPOSITIONS) {
            break;
        }
        j = w.step(j)?;
        // `the list of accounts for which payments are due is`: a relative clause, whose verb
        // has its own subject.
        if w.is(j, &["which", "whom", "whose", "what", "where"]) {
            return None;
        }
        if w.is(j, DETERMINERS) {
            j = w.step(j)?;
        }
        j = w.step(j)?;
        if !w.is(j, PREPOSITIONS) && singular_verb(w.low(j)).is_none() {
            j = w.step(j)?;
        }
    }
    let fix = singular_verb(w.low(j))?;
    // `which one of the girls do you like`: the subject comes after the verb.
    if w.is(j + 1, SUBJECT_PRONOUNS) {
        return None;
    }
    // `if one of the servers were down`: the subjunctive.
    if w.low(j) == "were" && matches!(w.prev(start), "if" | "unless" | "though" | "wish") {
        return None;
    }
    w.issue(j, "The verb doesn't agree with its subject", [fix])
}

/// Simple pasts and their past participles, where the two differ.
const PAST_PARTICIPLES: &[(&str, &str)] = &[
    ("went", "gone"),
    ("ate", "eaten"),
    ("wrote", "written"),
    ("came", "come"),
    ("saw", "seen"),
    ("did", "done"),
    ("took", "taken"),
    ("gave", "given"),
    ("began", "begun"),
    ("drank", "drunk"),
    ("ran", "run"),
    ("swam", "swum"),
    ("knew", "known"),
    ("threw", "thrown"),
    ("broke", "broken"),
    ("spoke", "spoken"),
    ("chose", "chosen"),
    ("froze", "frozen"),
    ("stole", "stolen"),
    ("drove", "driven"),
    ("rode", "ridden"),
    ("fell", "fallen"),
    ("flew", "flown"),
    ("grew", "grown"),
    ("blew", "blown"),
    ("drew", "drawn"),
    ("shook", "shaken"),
    ("sang", "sung"),
    ("rang", "rung"),
    ("sank", "sunk"),
    ("wore", "worn"),
    ("tore", "torn"),
    ("became", "become"),
    ("forgave", "forgiven"),
    ("mistook", "mistaken"),
    ("arose", "arisen"),
    ("shrank", "shrunk"),
    ("withdrew", "withdrawn"),
];

const MODALS: &[&str] = &["could", "would", "should", "might", "must", "may", "will", "shall", "can"];

/// Whether word `i` (`have`, `has`, `had`) has its subject just before it: a pronoun starting a
/// clause (`she has`), a noun after a determiner starting one (`the team has`), or a modal
/// (`should have`). Not `the car he had broke down`, where `had` means owning.
fn has_subject_before(w: &Words, i: usize) -> bool {
    if MODALS.contains(&w.prev(i)) {
        return true;
    }
    let Some(s) = i.checked_sub(1).filter(|&s| w.joined(s)) else { return false };
    (w.is(s, SUBJECT_PRONOUNS) && w.starts_clause(s) && w.prev(s) != "what")
        || (s > 0 && w.joined(s - 1) && w.is(s - 1, DETERMINERS) && w.starts_clause(s - 1) && w.prev(s - 1) != "what")
}

/// `has went`, `should have ate`, `I've saw`: after `have` the past participle, not the simple past.
fn past_after_have(w: &Words, i: usize) -> Option<Issue> {
    let aux = w.low(i);
    let contracted = aux.ends_with("'ve");
    if !(contracted || matches!(aux, "have" | "has" | "had" | "having")) {
        return None;
    }
    let j = w.step(i)?;
    let (past, fix) = PAST_PARTICIPLES.iter().find(|(past, _)| *past == w.low(j))?;
    // `we have saw blades`: `saw` is also a noun, so only before an object or the clause's end.
    let noun = *past == "saw" && !(w.ends_clause(j) || w.is(j + 1, DETERMINERS) || w.is(j + 1, &["it", "him", "her", "them", "me", "us", "you"]));
    if noun || w.is_name(j) || !(contracted || aux == "having" || has_subject_before(w, i)) {
        return None;
    }
    w.issue(j, format!("Use the past participle after \"{}\"", w.word(i)), [*fix])
}

/// Words before a subject that make a participle after it right (`have you seen`, `is he
/// gone`, `had I known`).
const BEFORE_INVERTED_SUBJECT: &[&str] = &["am", "is", "are", "was", "were", "be", "been", "being", "get", "got", "want", "need", "keep", "leave"];

/// `I seen it`, `they done it`: a past participle with no `have` before it.
fn participle_without_have(w: &Words, i: usize) -> Option<Issue> {
    let subject = w.low(i);
    let roman_i = i > 0
        && w.joined(i - 1)
        && ((w.word(i - 1).chars().next().is_some_and(char::is_uppercase) && !(w.is(i - 1, CLAUSE_START) || w.is(i - 1, SUBORDINATORS)))
            || w.is(i - 1, ROMAN_HEADWORDS));
    let pronoun = matches!(subject, "he" | "she" | "we" | "they") || (w.word(i) == "I" && !roman_i) || (subject == "you" && w.starts_clause(i));
    if !pronoun {
        return None;
    }
    let before = w.prev(i);
    let contracted = ["n't", "'s", "'re", "'ve", "'d", "'ll", "'m"].iter().any(|c| before.ends_with(c));
    // A compound subject may follow its verb (`have Alice and I done`, `are he and she gone`).
    let compound = matches!(before, "and" | "or" | "nor");
    if contracted || compound || matches!(before, "have" | "has" | "had") || MODALS.contains(&before) || BEFORE_INVERTED_SUBJECT.contains(&before) {
        return None;
    }
    let j = w.step(i)?;
    // `run`, `come` and `become` are also the present (`they run`).
    let (past, part) = PAST_PARTICIPLES.iter().find(|(_, part)| *part == w.low(j) && !matches!(*part, "run" | "come" | "become"))?;
    let have = if matches!(subject, "he" | "she") { "has" } else { "have" };
    w.issue(
        j,
        format!("Use \"{past}\", or \"{have}\" before \"{}\"", w.word(j)),
        [past.to_string(), format!("{have} {part}")].iter().map(String::as_str),
    )
}

/// `if I brung my own`: a past that isn't standard English.
fn nonstandard_past(w: &Words, i: usize) -> Option<Issue> {
    if !w.is(i, &["brung", "brang"]) {
        return None;
    }
    w.issue(i, format!("\"{}\" isn't standard English", w.word(i)), ["brought"])
}

/// Adjectives that describe an action only as their adverb (`ran quick` → `quickly`).
const ADVERBS: &[(&str, &str)] = &[
    ("quick", "quickly"),
    ("slow", "slowly"),
    ("loud", "loudly"),
    ("careful", "carefully"),
    ("careless", "carelessly"),
    ("bad", "badly"),
    ("rapid", "rapidly"),
];

const INTENSIFIERS: &[&str] = &["very", "really", "so", "too", "extremely", "incredibly", "pretty"];

/// Simple pasts without `-ed` that name an action.
const IRREGULAR_PAST: &[&str] = &[
    "ran", "drove", "spoke", "wrote", "ate", "did", "rode", "swam", "sang", "threw", "drew", "flew", "built", "sent", "taught", "caught", "fought",
    "dealt",
];

/// Verbs whose adjective describes the subject or object, not the action (`seemed slow`,
/// `found it quick`, `went bad`), and words that start another clause (`how quick`).
const NOT_ACTION: &[&str] = &[
    "am",
    "is",
    "are",
    "was",
    "were",
    "be",
    "been",
    "being",
    "seem",
    "seems",
    "seemed",
    "look",
    "looks",
    "looked",
    "feel",
    "feels",
    "felt",
    "sound",
    "sounds",
    "sounded",
    "smell",
    "smells",
    "smelled",
    "smelt",
    "taste",
    "tastes",
    "tasted",
    "become",
    "becomes",
    "became",
    "remain",
    "remains",
    "remained",
    "stay",
    "stays",
    "stayed",
    "get",
    "gets",
    "got",
    "getting",
    "grow",
    "grows",
    "grew",
    "go",
    "goes",
    "went",
    "fall",
    "falls",
    "fell",
    "keep",
    "keeps",
    "kept",
    "turn",
    "turns",
    "turned",
    "appear",
    "appears",
    "appeared",
    "prove",
    "proves",
    "proved",
    "find",
    "finds",
    "found",
    "make",
    "makes",
    "made",
    "consider",
    "considers",
    "considered",
    "think",
    "thinks",
    "thought",
    "call",
    "calls",
    "called",
    "want",
    "wants",
    "wanted",
    "need",
    "needs",
    "needed",
    "like",
    "likes",
    "liked",
    "prefer",
    "prefers",
    "preferred",
    "leave",
    "leaves",
    "left",
    "mark",
    "marks",
    "marked",
    "flag",
    "flags",
    "flagged",
    "tag",
    "tags",
    "tagged",
    "label",
    "labels",
    "labeled",
    "labelled",
    "render",
    "renders",
    "rendered",
    "classify",
    "classifies",
    "classified",
    "pronounce",
    "pronounces",
    "pronounced",
    "show",
    "shows",
    "showed",
    "shown",
    "deem",
    "deemed",
    "rate",
    "rated",
    "judge",
    "judged",
    "believe",
    "believed",
    "hold",
    "held",
    "declare",
    "declared",
    "how",
    "that",
    "which",
    "who",
    "whom",
    "whose",
    "than",
    "as",
    "out",
    "not",
    "something",
    "anything",
    "nothing",
    "everything",
];

fn is_past_verb(w: &str) -> bool {
    (w.len() >= 5 && w.ends_with("ed") && !w.ends_with("eed")) || IRREGULAR_PAST.contains(&w)
}

/// `scanned my groceries very quick`: an adjective at the end of a clause whose verb is an
/// action (a simple past, at most four words before it) describes how it was done, so it is the
/// adverb. Quiet after linking verbs (`seemed slow`, `is the updated build slow`), verbs taking
/// an object's description (`found it quick`, `marked the block bad`) and phrases such as `out
/// loud` or `loud and clear`.
fn adverb_for_action(w: &Words, i: usize) -> Option<Issue> {
    let (_, adverb) = ADVERBS.iter().find(|(adj, _)| *adj == w.low(i))?;
    if !w.ends_clause(i) || (w.low(i) == "loud" && w.next(i) == "and") {
        return None;
    }
    let mut k = i;
    if INTENSIFIERS.contains(&w.prev(k)) {
        k -= 1;
    }
    // Not an infinitive (`started to slow`), preposition object (`from fast to slow`), or noun
    // (`accepted the bad`).
    let before = w.prev(k);
    if DETERMINERS.contains(&before) || PREPOSITIONS.contains(&before) || before == "to" {
        return None;
    }
    // The whole window up to the clause's start: a linking verb anywhere in it (`is the updated
    // build slow`) makes the adjective describe a noun.
    let mut action = false;
    for _ in 0..4 {
        let Some(p) = k.checked_sub(1).filter(|&p| w.joined(p)) else { break };
        k = p;
        let t = w.low(k);
        if CLAUSE_START.contains(&t) {
            break;
        }
        if NOT_ACTION.contains(&t) || ["n't", "'s", "'re", "'m"].iter().any(|c| t.ends_with(c)) {
            return None;
        }
        // `the cached response`: a participle describing a noun, not the verb.
        action |= is_past_verb(t) && !DETERMINERS.contains(&w.prev(k));
    }
    if !action {
        return None;
    }
    w.issue(i, "Use an adverb to say how something was done", [*adverb])
}

/// Words before `its` (not `it's`): prepositions and verbs taking an object (`in its place`,
/// `lost its connection`).
const BEFORE_ITS: &[&str] = &[
    "of", "in", "on", "with", "by", "from", "at", "into", "onto", "under", "over", "through", "within", "without", "for", "lost", "lose", "loses",
    "losing", "reached", "changed", "kept", "keeps", "has", "had",
];

const COMPARATIVES: &[&str] = &[
    "more", "less", "fewer", "better", "worse", "greater", "bigger", "smaller", "faster", "slower", "higher", "lower", "larger", "longer", "shorter",
    "older", "younger", "earlier", "later", "easier", "harder", "cheaper", "further", "farther", "closer", "nearer", "sooner", "deeper", "wider",
];

/// Words before `effect` (the result), not `affect` (the verb).
const BEFORE_EFFECT: &[&str] = &[
    "an",
    "the",
    "side",
    "positive",
    "negative",
    "adverse",
    "significant",
    "major",
    "minor",
    "big",
    "huge",
    "little",
    "great",
    "lasting",
    "desired",
    "net",
    "overall",
    "cumulative",
    "ripple",
    "domino",
    "opposite",
    "same",
];

/// Words before the verb `affect` (not `effect`, which as a verb means to bring about: `will
/// effect change`).
const BEFORE_AFFECT: &[&str] = &[
    "will",
    "would",
    "could",
    "can",
    "may",
    "might",
    "must",
    "should",
    "shall",
    "won't",
    "wouldn't",
    "can't",
    "couldn't",
    "doesn't",
    "didn't",
    "don't",
    "does",
    "did",
    "not",
    "negatively",
    "positively",
    "adversely",
    "directly",
    "greatly",
    "seriously",
    "significantly",
    "badly",
    "severely",
];

/// What `effect` brings about after a modal (`will effect change`, `could effect service`): it
/// is right before these.
const EFFECT_OBJECTS: &[&str] = &[
    "change",
    "changes",
    "reform",
    "reforms",
    "service",
    "delivery",
    "payment",
    "payments",
    "waiver",
    "transfer",
    "transfers",
    "settlement",
    "repair",
    "repairs",
    "cure",
    "merger",
    "sale",
    "purchase",
    "compromise",
    "rescue",
    "entry",
    "improvement",
    "improvements",
    "transformation",
    "transition",
    "cancellation",
    "termination",
    "release",
    "recovery",
];

/// Whether `effect` (word `i`) brings something about: one of [`EFFECT_OBJECTS`] follows it,
/// past a determiner and up to two words describing it (`effect a real, lasting change`).
fn effect_brings_about(w: &Words, i: usize) -> bool {
    let Some(mut j) = w.step(i) else { return false };
    if w.is(j, DETERMINERS) {
        let Some(n) = w.step(j) else { return false };
        j = n;
    }
    for _ in 0..3 {
        if w.is(j, EFFECT_OBJECTS) {
            return true;
        }
        if w.is(j, &["and", "or"]) || w.is(j, PREPOSITIONS) {
            return false;
        }
        let Some(n) = w.step(j) else { return false };
        j = n;
    }
    false
}

/// Nouns `principal` (main), not `principle` (a rule), describes.
const AFTER_PRINCIPAL: &[&str] = &[
    "reason",
    "reasons",
    "cause",
    "causes",
    "investigator",
    "investigators",
    "author",
    "authors",
    "source",
    "sources",
    "amount",
    "concern",
    "concerns",
    "component",
    "components",
    "goal",
    "goals",
    "aim",
    "purpose",
    "factor",
    "factors",
    "role",
    "roles",
    "office",
    "sum",
    "balance",
    "residence",
    "owner",
    "owners",
    "dancer",
    "character",
    "characters",
    "engineer",
    "engineers",
    "architect",
    "architects",
    "consultant",
    "consultants",
    "city",
];

/// Whether a word up to four before `i`, in its phrase, compares (`more laid back than`).
fn comparative_before(w: &Words, i: usize) -> bool {
    let mut k = i;
    for _ in 0..4 {
        let Some(p) = k.checked_sub(1).filter(|&p| w.joined(p)) else { return false };
        k = p;
        if w.is(k, COMPARATIVES) {
            return true;
        }
    }
    false
}

/// Whether word `i` is in an `if`/`when` clause (`if the load is higher then 2 nodes are
/// added`), looking back at most ten words in its phrase.
fn in_condition(w: &Words, i: usize) -> bool {
    let mut k = i;
    for _ in 0..10 {
        let Some(p) = k.checked_sub(1).filter(|&p| w.joined(p)) else { return false };
        k = p;
        if w.is(k, &["if", "when", "whenever", "once", "unless"]) {
            return true;
        }
    }
    false
}

/// The word two before `i` in its phrase, in lower case (`""` when there is none).
fn prev2<'w>(w: &'w Words, i: usize) -> &'w str {
    i.checked_sub(1).filter(|&p| w.joined(p)).map_or("", |p| w.prev(p))
}

/// `then` for `than` after a comparison, when what follows can only be its other side.
fn then_for_than(w: &Words, i: usize) -> bool {
    let (prev, next) = (w.prev(i), w.next(i));
    // `one or the other then click OK`: a sequence.
    prev == "rather"
        || (prev == "other" && !matches!(prev2(w, i), "the" | "each"))
        || (COMPARATIVES.contains(&prev)
            && (matches!(next, "ever" | "usual" | "expected" | "before" | "necessary" | "needed" | "average")
                || (next.starts_with(|c: char| c.is_ascii_digit()) && !in_condition(w, i))))
}

/// `they're` where a place is meant (`put them over they're by the door`).
fn theyre_for_there(w: &Words, i: usize) -> bool {
    matches!(w.prev(i), "over" | "up" | "down" | "out" | "in" | "from" | "near" | "around")
        && (w.ends_clause(i) || matches!(w.next(i), "by" | "on" | "at" | "near" | "next" | "with"))
}

/// Words before `of it's` naming a part of it (`all of it's gone`), where `it's` is right.
const QUANTITIES: &[&str] =
    &["all", "none", "half", "most", "rest", "some", "any", "part", "much", "each", "lot", "lots", "bit", "majority", "remainder", "whole"];

/// `it's` where the possessive `its` is meant, staying quiet when `on`/`over`/`through` ends an
/// earlier adverbial phrase (`early on it's hard`, `from here on it's downhill`, `once it's
/// over it's easy`), after a part of it (`all of it's gone`) or when the next word can only
/// follow `it is`/`it has`.
fn its_for_contraction(w: &Words, i: usize, prev: &str, next: &str) -> bool {
    if next == "own" {
        return true;
    }
    if !BEFORE_ITS.contains(&prev) {
        return false;
    }
    if matches!(
        next,
        "a" | "an"
            | "the"
            | "not"
            | "been"
            | "going"
            | "getting"
            | "too"
            | "so"
            | "up"
            | "still"
            | "just"
            | "already"
            | "almost"
            | "here"
            | "there"
            | "about"
            | "done"
            | "ready"
    ) {
        return false;
    }
    let prev2 = prev2(w, i);
    if prev == "on" && matches!(prev2, "now" | "early" | "later" | "further" | "moving" | "going" | "coming" | "here" | "there" | "then") {
        return false;
    }
    if prev == "of" && QUANTITIES.contains(&prev2) {
        return false;
    }
    if matches!(prev, "over" | "through") && matches!(prev2, "it's" | "is" | "was" | "are" | "were") {
        return false;
    }
    true
}

/// Whether word `j` is an article: `an`, `the`, or `a` in lower case that isn't `A/B` or `a
/// priori`.
fn is_article(w: &Words, j: usize) -> bool {
    match w.word(j) {
        "a" => !w.gap(j).is_some_and(|g| g.starts_with('/')) && !matches!(w.next(j), "priori" | "posteriori"),
        _ => w.is(j, &["an", "the"]),
    }
}

/// Verbs after which `their` may start a clause (`I think their going to win`).
const CLAUSE_VERBS: &[&str] =
    &["think", "thinks", "thought", "know", "knew", "hope", "guess", "believe", "sure", "say", "says", "said", "bet", "suspect", "feel"];

/// Words often confused with one that sounds the same, where the words around them tell which
/// one is meant: `lost it's connection`, `their going to`, `over they're`, `your welcome`,
/// `more then ever`, `will effect morale`, `the principle reason`.
fn confused_word(w: &Words, i: usize) -> Option<Issue> {
    let (prev, next) = (w.prev(i), w.next(i));
    let article_next = w.joined(i) && is_article(w, i + 1);
    // `to their going to trial`: the possessive before a gerund.
    let their_starts = w.starts_clause(i) || CLAUSE_VERBS.contains(&prev);
    let (fix, message) = match w.low(i) {
        "it's" if its_for_contraction(w, i, prev, next) => ("its", "Use \"its\" for something belonging to it"),
        "its" if article_next || matches!(next, "been" | "not") => ("it's", "Use \"it's\" for \"it is\" or \"it has\""),
        "your" if article_next || next == "not" || (next == "welcome" && w.ends_clause(i + 1) && w.starts_clause(i)) => {
            ("you're", "Use \"you're\" for \"you are\"")
        }
        "their" if their_starts && (next == "not" || (next == "going" && w.next(i + 1) == "to")) => ("they're", "Use \"they're\" for \"they are\""),
        "their" if matches!(next, "is" | "are" | "was" | "were" | "isn't" | "aren't" | "wasn't" | "weren't") => ("there", "Use \"there\" here"),
        "they're" if next == "own" || matches!(prev, "of" | "with" | "into") => ("their", "Use \"their\" for something belonging to them"),
        "they're" if theyre_for_there(w, i) => ("there", "Use \"there\" for a place"),
        "then" if then_for_than(w, i) => ("than", "Use \"than\" in a comparison"),
        "than" if matches!(prev, "since" | "until" | "till") || (matches!(prev, "back" | "by") && !comparative_before(w, i)) => {
            ("then", "Use \"then\" for a time")
        }
        "affect" if BEFORE_EFFECT.contains(&prev) => ("effect", "Use \"effect\" for the result; \"affect\" is the verb"),
        "affects" if BEFORE_EFFECT.contains(&prev) => ("effects", "Use \"effect\" for the result; \"affect\" is the verb"),
        "effect" if BEFORE_AFFECT.contains(&prev) && !w.ends_clause(i) && !effect_brings_about(w, i) => {
            ("affect", "Use \"affect\" for the verb; \"effect\" is the result")
        }
        "principle" if AFTER_PRINCIPAL.contains(&next) => ("principal", "Use \"principal\" for \"main\""),
        _ => return None,
    };
    w.issue(i, message, [fix])
}

/// `could of`, `should of`, `you must of`: `have` after a modal. `might`, `must` and `may` only
/// after a pronoun, as they are also nouns (`the might of the army`, `May of 2020`). Quiet before
/// formal phrases with `of` (`would of course`, `of necessity`, `of right`, `should of all
/// people`, `could of its own motion`).
fn modal_of(w: &Words, i: usize) -> Option<Issue> {
    let after = w.next(i + 1);
    let formal = matches!(after, "course" | "necessity" | "right" | "all")
        || (matches!(after, "its" | "his" | "her" | "their" | "our" | "my" | "your") && w.next(i + 2) == "own");
    if w.next(i) != "of" || formal {
        return None;
    }
    let modal = match w.low(i) {
        "could" | "would" | "should" => true,
        "must" | "might" | "may" => SUBJECT_PRONOUNS.contains(&w.prev(i)) || w.prev(i) == "who",
        _ => false,
    };
    if !modal {
        return None;
    }
    w.issue(i + 1, "Use \"have\" here, not \"of\"", ["have"])
}
