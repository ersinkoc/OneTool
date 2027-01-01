//! Resolve the user's request locally. Only the effective mode is checkpointed;
//! resuming a saved plan must not reinterpret its goal with newer heuristics.
use super::Mode;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Access {
    ReadOnly,
    Disposable,
    Workspace,
}

impl Mode {
    pub(super) fn select(goal: &str) -> Self {
        let text = normalized(goal);
        if Self::constrained(&text) {
            return Self::Inspect;
        }
        // After `Edit:` a later sentence is a reason, not a question: "Nedeni" in
        // it must not read as "neden". "Edit: nasıl yapmalıyım?" stays one.
        if labelled(&text) {
            let first = sentences(text.trim_start().lines().next().unwrap_or_default());
            return Self::requested(first.take(1).collect::<String>().as_str());
        }
        Self::requested(&text)
    }

    /// Why a request for a change stays read-only, if its wording hides that.
    /// A ban on every edit needs no explanation; an unclear one does.
    pub(super) fn withheld(goal: &str) -> Option<&'static str> {
        let text = normalized(goal);
        if !Self::constrained(&text) {
            return None;
        }
        if labelled(&text) {
            return Some(
                "Read-only although the request starts with Edit:, because it also forbids or holds back changes. Leave that out to allow them.",
            );
        }
        // Advise only what works: ask the same rules about the labelled request.
        let first = text.lines().flat_map(sentences).next().unwrap_or_default();
        ((asks(first) || Self::requested(&text).access() == Access::Workspace)
            && !Self::constrained(&format!("edit: {}", text.trim_start())))
        .then_some(
            "Read-only: a sentence that OneTool does not recognize could extend the limit to every file. If only the named parts are off limits, start the request with Edit:",
        )
    }

    /// What the request asks for, apart from any ban in it.
    fn requested(text: &str) -> Self {
        // A pasted plan, example or acceptance criterion is not a request to edit.
        let first = text.trim().lines().next().unwrap_or_default();
        let request = Self::words(first);
        let mut action = request.as_str();
        let prefixes = ["please ", "can you ", "could you ", "would you ", "lütfen "];
        while let Some(rest) = prefixes.iter().find_map(|p| action.strip_prefix(p)) {
            action = rest;
        }
        match Self::hint(action) {
            // "Run the tests and fix the failures" asks for more than its first words.
            found @ (None | Some(Self::Verify)) => later_request(text).or(found),
            found => found,
        }
        .unwrap_or(Self::Inspect)
    }

    fn words(s: &str) -> String {
        s.split(|c: char| !c.is_alphanumeric() && c != '\'')
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn constrained(text: &str) -> bool {
        // Constraints apply even on subsequent lines, including after Edit:.
        // English phrases match whole words only, so "no changeset" stays a
        // request. A Turkish negation stem matches at a word start with any
        // suffix (dokunmayın, değiştirmeden, dokunmamalısın), so unknown forms
        // stay read-only; only known affirmative continuations are excluded.
        // "Don't change the tests" limits an edit instead of forbidding it, but
        // only if every word of what it protects is known. `Edit:` cannot lift a
        // ban, but other sentences then no longer have to be known.
        const ENGLISH: [&str; 33] = [
            "read only",
            "do not edit",
            "don't edit",
            "do not modify",
            "don't modify",
            "do not change",
            "don't change",
            "no changes",
            "no file changes",
            "no code changes",
            "without making changes",
            "without making any changes",
            "do not make changes",
            "don't make changes",
            "do not make any changes",
            "don't make any changes",
            "no edits",
            "no writes",
            "without editing",
            "without changing",
            "without modifying",
            "without writing",
            "do not write",
            "don't write",
            "don't touch",
            "do not touch",
            "do not fix",
            "don't fix",
            "do not make edits",
            "don't make edits",
            "without touching the code",
            "without touching any",
            "without touching files",
        ];
        const TURKISH: [&str; 12] = [
            "dosyalara yazma",
            "dosya yazma",
            "yazmadan",
            "değişiklik yapmadan",
            "salt okunur",
            "sadece oku",
            "yalnızca oku",
            "değiştirme",
            "değişiklik yapma",
            "dokunma",
            "düzenleme yapma",
            "düzeltme yapma",
        ];
        let bans = |text: &str| -> usize {
            let all = format!(" {} ", Self::words(text));
            let english = ENGLISH
                .iter()
                .map(|phrase| all.matches(&format!(" {phrase} ")).count());
            let turkish = TURKISH.iter().map(|stem| {
                all.match_indices(&format!(" {stem}"))
                    .filter(|(at, found)| {
                        let rest = all[at + found.len()..].split(' ').next();
                        !Self::affirmative(rest.unwrap_or_default())
                    })
                    .count()
            });
            english.chain(turkish).sum()
        };
        let sentences = || text.lines().flat_map(sentences);
        let total = bans(text);
        // Counting the whole text too finds a ban that punctuation splits.
        sentences().any(forbids)
            || (total > 0
                && (total != sentences().map(bans).sum::<usize>()
                    || sentences().any(|sentence| bans(sentence) != limits(sentence))
                    || !(if labelled(text) {
                        open_to_edits(text)
                    } else {
                        settled(text)
                    })))
    }

    /// Continuations that turn a Turkish negation stem into an unrelated or
    /// affirmative word: the infinitive (değiştirmek, dokunmaktan) and
    /// dokunmatik. "-ksizin" (without doing) remains a negation.
    fn affirmative(rest: &str) -> bool {
        rest.starts_with("ti")
            || (rest.starts_with('k') && !rest.starts_with("ksiz") && !rest.starts_with("ksız"))
    }

    /// What the first words of the line ask for, or None if they are unknown.
    fn hint(action: &str) -> Option<Self> {
        let verb = action.split_whitespace().next().unwrap_or_default();
        // Requesting a plan is not the same as asking to implement it.
        let asks_for_plan = matches!(verb, "create" | "write" | "build" | "make" | "draft")
            && action.split_whitespace().any(|word| word == "plan");
        if asks_for_plan
            || action.contains("planı yaz")
            || action.contains("plan oluştur")
            || action.contains("plan yaz")
        {
            return Some(Self::Inspect);
        }
        if matches!(
            verb,
            "how"
                | "why"
                | "what"
                | "where"
                | "explain"
                | "describe"
                | "suggest"
                | "review"
                | "inspect"
                | "analyze"
                | "analyse"
                | "plan"
                | "propose"
                | "scan"
                | "show"
                | "list"
                | "read"
                | "summarize"
                | "audit"
                | "question"
        ) || [
            "nasıl",
            "neden",
            "incele",
            "açıkla",
            "analiz et",
            "öner",
            "fikir",
            "plan öner",
            "önerilen plan",
        ]
        .iter()
        .any(|phrase| action.contains(phrase))
        {
            return Some(Self::Inspect);
        }
        // "Find the bug" is a question, but "find the bug and fix it" is not.
        // Match requests, not mentions of verbs in questions or proposed plans.
        match verb {
            "verify" | "validate" | "doğrula" => return Some(Self::Verify),
            "test" if !action.starts_with("test ekle") => return Some(Self::Verify),
            "run"
                if action.starts_with("run tests")
                    || action.starts_with("run the tests")
                    || action.starts_with("run cargo test") =>
            {
                return Some(Self::Verify);
            }
            "check" if action.starts_with("check that ") => return Some(Self::Verify),
            "fix" | "debug" | "repair" => return Some(Self::Bug),
            "implement" | "refactor" | "add" | "build" | "create" => return Some(Self::Feature),
            "edit" | "update" | "change" | "replace" | "rename" | "revise" | "save" | "write"
            | "modify" | "continue" | "remove" => return Some(Self::Edit),
            _ => (),
        }
        Self::trailing_action(action)
    }

    fn trailing_action(action: &str) -> Option<Self> {
        // Turkish requests usually put the action last, before an optional question particle.
        let mut tail = action.split_whitespace().rev();
        let mut last = tail.next().unwrap_or_default();
        if matches!(
            last,
            "misin" | "mısın" | "musun" | "müsün" | "misiniz" | "mısınız" | "musunuz" | "müsünüz"
        ) {
            last = tail.next().unwrap_or_default();
        }
        let mode = match last {
            "düzelt" | "düzeltir" | "düzeltebilir" | "onar" | "onarır" | "onarabilir" => {
                Self::Bug
            }
            "ekle" | "ekler" | "ekleyebilir" | "oluştur" | "oluşturur" | "oluşturabilir"
            | "uygula" | "uygular" | "uygulayabilir" => Self::Feature,
            "güncelle" | "günceller" | "güncelleyebilir" | "düzenle" | "değiştir" | "yaz" => {
                Self::Edit
            }
            "doğrula" | "doğrular" | "doğrulayabilir" => Self::Verify,
            "çalıştır" | "çalıştırır" | "çalıştırabilir" if action.contains("test") => {
                Self::Verify
            }
            "et" | "eder" | "edebilir" if tail.next() == Some("test") => Self::Verify,
            _ => return None,
        };
        Some(mode)
    }

    pub(super) fn access(self) -> Access {
        match self {
            Self::Inspect => Access::ReadOnly,
            Self::Verify => Access::Disposable,
            Self::Edit | Self::Bug | Self::Feature => Access::Workspace,
        }
    }

    // Complexity controls when to check the project, never whether writes are allowed.
    pub(super) fn needs_milestones(self) -> bool {
        matches!(self, Self::Bug | Self::Feature)
    }
}

/// A request that the first words do not show. Real text describes changes in
/// endless ways, so only a few complete shapes count, never a verb inside other
/// words: "Delete the last row and the page crashes" is a report.
fn later_request(text: &str) -> Option<Mode> {
    // Quoted text reports what somebody said, and a plan lists steps.
    let words = Mode::words(text);
    let told = |w: &str| w.starts_with("plan") || ["proposed", "analysis", "dry"].contains(&w);
    if text.contains(['"', '“', '„', '«', '`']) || words.split(' ').any(told) {
        return None;
    }
    let all: Vec<_> = text.lines().flat_map(sentences).collect();
    // The request stands on the first line; the rest may only leave it alone.
    let first = text
        .trim()
        .lines()
        .next()
        .map_or(0, |l| sentences(l).count());
    let (at, mode) = all
        .iter()
        .enumerate()
        .take(first)
        .find_map(|(i, sentence)| {
            fix(sentence)
                .or_else(|| wish(sentence).filter(|_| i == 0))
                .or_else(|| turkish(sentence, i == 0))
                .map(|mode| (i, mode))
        })?;
    let clear =
        !all[..at].iter().any(|s| holds_back(s)) && all[at + 1..].iter().all(|s| harmless(s));
    clear.then_some(mode)
}

/// What may follow a request without changing it.
fn harmless(sentence: &str) -> bool {
    limits(sentence) > 0
        || [
            "thanks",
            "thank you",
            "teşekkürler",
            "sağ ol",
            "keep the tests unchanged",
            "run the tests",
            "testleri çalıştır",
        ]
        .contains(&Mode::words(sentence).as_str())
}

/// A sentence before the request that already takes it back or puts it off, or
/// that makes the assistant's own words the thing to fix. Plain negations stay
/// allowed inside a sentence: "The page does not load" is a reason.
fn holds_back(sentence: &str) -> bool {
    let words = Mode::words(polite(sentence));
    ["no ", "don't ", "do not ", "never ", "hiçbir "]
        .iter()
        .any(|start| words.starts_with(start))
        || words.split(' ').any(|w| {
            [
                "answer",
                "reply",
                "summary",
                "response",
                "report",
                "message",
                "keep",
                "leave",
                "chat",
                "wait",
                "hold",
                "refrain",
                "avoid",
                "approval",
                "approve",
                "approved",
                "permission",
                "later",
                "tomorrow",
                "kalsın",
                "sonra",
                "yarın",
                "önce",
                "şimdilik",
            ]
            .contains(&w)
                || [
                    "yanıt", "cevap", "cevab", "özet", "mesaj", "bekle", "onay", "izin", "izni",
                ]
                .iter()
                .any(|s| w.starts_with(s))
        })
}

/// Text with a limited ban stays a request only if nothing else in it can
/// forbid the change: from the request on, every sentence must be known.
/// "Do not save anything", "Source files too" and "Wait for me" are not.
fn settled(text: &str) -> bool {
    const DOUBT: [&str; 7] = [
        "just",
        "only",
        "explain",
        "sadece",
        "yalnızca",
        "açıkla",
        "vazgeçtim",
    ];
    if Mode::words(text).split(' ').any(|w| DOUBT.contains(&w)) {
        return false;
    }
    let all: Vec<_> = text.lines().flat_map(sentences).collect();
    let Some(at) = all.iter().position(|s| asks(s)) else {
        return false;
    };
    !all[..at].iter().any(|s| limits(s) == 0 && holds_back(s))
        && all.iter().all(|s| single(s))
        && all[at + 1..]
            .iter()
            .all(|s| harmless(s) || fix(s).is_some())
}

/// A sentence that asks for work, in any of the known forms.
fn asks(sentence: &str) -> bool {
    fix(sentence).is_some()
        || Mode::hint(&Mode::words(polite(sentence)))
            .is_some_and(|m| m.access() != Access::ReadOnly)
        || turkish(sentence, true).is_some()
}

/// A sentence with a limited ban holds no other negation: "don't apply it,
/// don't touch the tests" asks for more than it names.
fn single(sentence: &str) -> bool {
    const NEGATIONS: [&str; 6] = ["don't", "not", "no", "never", "nothing", "without"];
    let words = Mode::words(sentence);
    let negations = words.split(' ').filter(|w| NEGATIONS.contains(w)).count();
    limits(sentence) == 0 || negations <= limits(sentence)
}

/// The user asked for edits in so many words: `Edit: fix the parser`.
fn labelled(text: &str) -> bool {
    text.trim_start().starts_with("edit:")
}

/// Other wording that asks to leave something alone, in padded words. If what it
/// names cannot be protected, as in "Keep the lexer unchanged", it must not be
/// passed over. "Users can never edit their profile" only describes a fault.
fn restricts(padded: &str) -> bool {
    const VERBS: [&str; 4] = ["change", "edit", "modify", "touch"];
    const ENDS: [&str; 16] = [
        "unchanged",
        "untouched",
        "alone",
        "as is",
        "as it is",
        "as they are",
        "not change",
        "not be changed",
        "not be edited",
        "not be modified",
        "not be touched",
        "kalsın",
        "kalmalı",
        "olduğu gibi bırak",
        "olduğu gibi bırakın",
        "değişmesin",
    ];
    VERBS.iter().any(|verb| {
        padded.starts_with(&format!(" never {verb} "))
            || ["must", "should", "may"]
                .iter()
                .any(|m| padded.contains(&format!(" you {m} not {verb} ")))
    }) || padded.contains(" without touching ")
        || ENDS.iter().any(|end| padded.ends_with(&format!(" {end} ")))
}

/// The counterpart of `settled` for a request that starts with `Edit:`. Reasons
/// and details may stand anywhere, so only known ways to wait, to withhold the
/// change or to continue the list of protected parts keep it read-only.
fn open_to_edits(text: &str) -> bool {
    const HOLDS: [&str; 24] = [
        "approval",
        "approve",
        "dry run",
        "in chat",
        "ask me first",
        "ask first",
        "hold off",
        "goes for",
        "vazgeçtim",
        "onay",
        "onayım",
        "onayımı",
        "onayla",
        "onaylamadan",
        "bekle",
        "bekleyin",
        "bekleyelim",
        "before applying",
        "before editing",
        "before writing",
        "bana sor",
        "elleme",
        "ellemeyin",
        "kaydetme",
    ];
    const LIMITERS: [&str; 6] = ["just", "only", "explain", "sadece", "yalnızca", "açıkla"];
    const WRITES: [&str; 7] = [
        "save", "apply", "write", "written", "commit", "sync", "kaydetme",
    ];
    let text = text.trim_start();
    let text = text.strip_prefix("edit:").unwrap_or(text);
    let all: Vec<_> = text.lines().flat_map(sentences).collect();
    let free = |sentence: &str| {
        let words = Mode::words(polite(sentence));
        let padded = format!(" {words} ");
        let has = |w: &str| padded.contains(&format!(" {w} "));
        let opens = |list: &[&str]| list.iter().any(|w| padded.starts_with(&format!(" {w} ")));
        let ends = |list: &[&str]| list.iter().any(|w| padded.ends_with(&format!(" {w} ")));
        single(sentence)
            && !HOLDS.iter().any(|w| has(w))
            && !opens(&LIMITERS)
            && !ends(&LIMITERS)
            && !opens(&["wait", "hold", "refrain", "şimdilik"])
            && !ends(&["later", "tomorrow", "yet", "sonra", "yarın"])
            && !(opens(&["leave"]) && spared(sentence).is_empty())
            && !(restricts(&padded) && limits(sentence) == 0 && spared(sentence).is_empty())
            && !(opens(&["do not", "don't", "never", "nothing", "no", "hiçbir"])
                && WRITES.iter().any(|w| has(w)))
    };
    // "Do not change the tests. Source files too." extends the ban before it.
    let extends = |before: &str, sentence: &str| {
        let words = Mode::words(sentence);
        let list: Vec<_> = words.split(' ').collect();
        let joined = ["or", "nor", "and", "ve", "veya"].contains(&list[0]);
        let added = ["too", "either", "also", "da", "de"].contains(&list[list.len() - 1]);
        limits(before) > 0
            && (before.trim_end().ends_with(',') || joined || (added && list.len() <= 5))
    };
    all.iter().all(|s| free(s)) && !all.windows(2).any(|pair| extends(pair[0], pair[1]))
}

/// The sentence without a polite opening. "Can you fix it?" is a request.
fn polite(sentence: &str) -> &str {
    let mut rest = sentence;
    while let Some(next) = ["please ", "can you ", "could you ", "would you ", "lütfen "]
        .iter()
        .find_map(|prefix| rest.strip_prefix(prefix))
    {
        rest = next;
    }
    rest
}

/// "Fix it", "Can you fix this?", "Please fix the rounding", "Find the bug and
/// fix it", "Run the tests and fix the failures".
fn fix(sentence: &str) -> Option<Mode> {
    const IT: [&str; 4] = ["it", "this", "that", "them"];
    let asked = polite(sentence);
    let words = Mode::words(asked);
    let words = words.strip_suffix(" please").unwrap_or(&words);
    // A question needs its polite opening: "Fix it?" asks whether to.
    if asked.contains([':', ';']) || (asked.ends_with('?') && asked == sentence) {
        return None;
    }
    let list: Vec<_> = words.split(' ').collect();
    let found = match list[..] {
        ["fix", object] => IT.contains(&object),
        // Without "please", "fix the naming here" may be somebody else's words.
        ["fix", "the" | "this", ref object @ ..] => {
            asked != sentence
                && object.len() <= 2
                && !asked.contains(',')
                && !object
                    .iter()
                    .any(|w| ["later", "first", "yourself", "tomorrow", "today"].contains(w))
        }
        ["find", "the", thing, "and", "fix", object] => {
            ["bug", "error", "problem", "cause", "issue", "crash", "leak"].contains(&thing)
                && IT.contains(&object)
        }
        ["look", "at", "the", ref thing @ .., "and", "fix", object] => {
            thing.len() <= 3 && IT.contains(&object)
        }
        ["there", "is", .., "fix", object] => {
            IT.contains(&object) && asked.contains(", fix ") && list.len() <= 20
        }
        [
            "run",
            "the",
            "tests",
            "and",
            "fix",
            "the" | "any" | "all",
            object,
        ] => ["failures", "errors", "problems"].contains(&object),
        ["find", "and", "fix", "the" | "this", _] => true,
        _ => false,
    };
    found.then_some(Mode::Bug)
}

/// "Help me fix the parser", "I want you to add CSV export".
fn wish(sentence: &str) -> Option<Mode> {
    let words = Mode::words(sentence.strip_prefix("please ").unwrap_or(sentence));
    let (help, action) = [
        "help me ",
        "i want you to ",
        "i need you to ",
        "i'd like you to ",
        "i would like you to ",
    ]
    .iter()
    .find_map(|w| {
        words
            .strip_prefix(w)
            .map(|action| (*w == "help me ", action))
    })?;
    let list: Vec<_> = action.split(' ').collect();
    let clear = (2..=14).contains(&list.len())
        && !sentence.contains([':', ';', '?', ','])
        && !list.iter().any(|w| {
            [
                "your",
                "no",
                "nothing",
                "explanation",
                "up",
                "me",
                "how",
                "why",
                "what",
                "by",
                "but",
                "if",
                "when",
                "only",
                "just",
                "or",
                "context",
                "answer",
                "understanding",
                "not",
                "later",
                "after",
                "before",
                "without",
            ]
            .contains(w)
        });
    let mode = match list[0] {
        "fix" => Mode::Bug,
        "add" | "implement" | "refactor" => Mode::Feature,
        "update" | "rename" | "remove" | "replace" | "change" if !help => Mode::Edit,
        _ => return None,
    };
    clear.then_some(mode)
}

/// "Hatayı düzeltin", "Hatayı düzeltmeni istiyorum", "Hatayı düzelt ve testleri
/// çalıştır", "Hatayı düzelt, testleri değiştirme". Everything before the
/// command must be short and plain, because a report can end in one too.
fn turkish(sentence: &str, opens: bool) -> Option<Mode> {
    let words = Mode::words(polite(sentence));
    let request = [" ve testleri çalıştır", " ve testleri çalıştırın"]
        .iter()
        .find_map(|end| words.strip_suffix(end));
    let (request, forms) = if let Some(request) = request {
        (
            request.to_owned(),
            &["", "in", "yin", "ın", "iniz", "yiniz"][..],
        )
    } else if let Some((at, _)) = protected(sentence) {
        (
            Mode::words(&sentence[..at]),
            &["", "in", "yin", "ın", "iniz", "yiniz"][..],
        )
    } else if let Some(request) = words.strip_suffix(" istiyorum") {
        (
            request.to_owned(),
            &["meni", "manı", "menizi", "manızı"][..],
        )
    } else {
        (words, &["", "in", "yin", "ın", "iniz", "yiniz"][..])
    };
    let list: Vec<_> = request.split(' ').collect();
    let asked = polite(sentence) != sentence;
    let clear = (if asked { 1 } else { 2 }..=8).contains(&list.len())
        && !sentence.contains([':', '?'])
        && !list.iter().any(|w| {
            [
                "ve",
                "ama",
                "diyor",
                "dedi",
                "diye",
                "mesaj",
                "mesajı",
                "kendim",
                "ben",
                "sadece",
                "nasıl",
                "neden",
                "ne",
                "neyi",
                "kim",
                "sonra",
                "yarın",
                "için",
                "yanıta",
                "cevaba",
                "kaydetmeden",
                "bana",
                "yanıtına",
                "cevabına",
                "menüden",
            ]
            .contains(w)
        });
    let last = list.last()?;
    let found = [
        ("düzelt", Mode::Bug),
        ("ekle", Mode::Feature),
        ("güncelle", Mode::Edit),
        ("kaldır", Mode::Edit),
    ]
    .into_iter()
    .find(|(stem, _)| {
        last.strip_prefix(stem)
            .is_some_and(|end| forms.contains(&end))
    });
    // After a reason only a plain fix is clear: a guide or a message may well say
    // "eski sürümü kaldırın".
    let plain =
        asked && list.len() == 1 || matches!(list[..], ["bunu" | "şunu" | "hatayı" | "sorunu", _]);
    found
        // A bare "kaldır" is a label as well: "Düğmenin adı Kaldır".
        .filter(|(stem, mode)| {
            clear
                && !(*stem == "kaldır" && last == stem)
                && (opens || (plain && *mode == Mode::Bug))
        })
        .map(|(_, mode)| mode)
}

/// Split after a mark that ends a sentence; a dot inside `a.py` or `2.50` does not.
fn sentences(line: &str) -> impl Iterator<Item = &str> {
    let mut rest = line;
    std::iter::from_fn(move || {
        rest = rest.trim_start();
        let end = rest
            .match_indices(['.', '!', '?', ';'])
            .map(|(at, mark)| at + mark.len())
            .find(|end| rest[*end..].chars().next().is_none_or(char::is_whitespace))
            .unwrap_or(rest.len());
        let (sentence, next) = rest.split_at(end);
        rest = next;
        (!sentence.is_empty()).then_some(sentence)
    })
}

/// A name with an extension, such as `src/lexer.rs` or `a.py'yi`.
fn file(word: &str) -> bool {
    let word = word.split('\'').next().unwrap_or_default();
    word.trim_end_matches(['.', ',', ';', '!'])
        .rsplit_once('.')
        .is_some_and(|(stem, end)| {
            stem.chars().any(char::is_alphanumeric)
                && !matches!(stem, "e" | "i")
                && !stem.contains([':', '*'])
                && (1..=5).contains(&end.len())
                && end.starts_with(|c: char| c.is_ascii_alphabetic())
                && end.chars().all(|c| c.is_ascii_alphanumeric())
        })
}

/// A general ban that opens its sentence. Elsewhere the words describe
/// something: "Fix the bug where users can never edit their profile".
fn forbids(sentence: &str) -> bool {
    let words = Mode::words(sentence);
    let list: Vec<_> = words.split(' ').collect();
    let verb = |w: &str| ["edit", "modify", "change", "touch"].contains(&w);
    let (["you", "must" | "should" | "may", "not", v, .., last] | ["never", v, .., last]) =
        list[..]
    else {
        let nothing = [
            "fix nothing",
            "change nothing",
            "edit nothing",
            "add nothing",
        ];
        return nothing
            .iter()
            .any(|n| words == *n || sentence.starts_with(&format!("{n},")))
            || ["hiçbir şey yazma", "hiçbir şey yazmayın"].contains(&words.as_str());
    };
    verb(v) && ["file", "files", "code", "anything", "project", "repository"].contains(&last)
}

/// How many bans of a sentence only protect something named, as in "do not
/// change the tests". Every word must be known: "the tests or the engine",
/// "the tests before I approve" and a list that goes on in the next line do not
/// count, so they forbid every edit.
fn limits(sentence: &str) -> usize {
    protects(sentence).len()
}

/// What each limited ban of a sentence names. `limits` counts these, so the
/// request and the protection can never disagree.
fn protects(sentence: &str) -> Vec<Vec<&str>> {
    const BANS: [&str; 11] = [
        "do not edit ",
        "don't edit ",
        "do not modify ",
        "don't modify ",
        "do not change ",
        "don't change ",
        "do not touch ",
        "don't touch ",
        "without changing ",
        "without modifying ",
        "no changes to ",
    ];
    let sentence = sentence.trim_end_matches(['.', '!', ';', '?']);
    let english = BANS
        .iter()
        .filter_map(|ban| {
            sentence
                .rsplit_once(ban)
                .filter(|(before, _)| before.is_empty() || before.ends_with(' '))
        })
        .filter_map(|(_, object)| named_parts(object));
    english
        .chain(protected(sentence).map(|(_, parts)| parts))
        .collect()
}

/// The parts in the object of a ban, if every word of it is known.
fn named_parts(object: &str) -> Option<Vec<&str>> {
    const FILLERS: [&str; 14] = [
        "the", "any", "of", "or", "and", "existing", "current", "public", "our", "my", "its",
        "please", "file", "files",
    ];
    const PARTS: [&str; 17] = [
        "test",
        "tests",
        "api",
        "apis",
        "behavior",
        "behaviour",
        "interface",
        "interfaces",
        "signature",
        "signatures",
        "docs",
        "documentation",
        "readme",
        "changelog",
        "dependencies",
        "formatting",
        "snapshots",
    ];
    let words: Vec<_> = object
        .split_whitespace()
        .map(|w| w.trim_end_matches(','))
        .collect();
    let part = |w: &str| PARTS.contains(&w) || file(w);
    let known = words.iter().enumerate().all(|(i, w)| match *w {
        // "the test files", but not "the tests and the files".
        "file" | "files" => i > 0 && matches!(words[i - 1], "test" | "tests"),
        w => part(w) || FILLERS.contains(&w),
    });
    let open = words.last().is_some_and(|w| ["or", "and"].contains(w));
    let parts: Vec<_> = words.into_iter().filter(|w| part(w)).collect();
    (known && !open && !parts.is_empty()).then_some(parts)
}

/// Wording that never made a task read-only but still asks to leave something
/// alone: "Never change the tests", "Keep the tests unchanged".
fn spared(sentence: &str) -> Vec<Vec<&str>> {
    let sentence = sentence.trim_end_matches(['.', '!', ';', '?']);
    let mut found = Vec::new();
    for start in [
        "without touching ",
        "must not ",
        "should not ",
        "may not ",
        "never ",
        "not to ",
    ] {
        let Some((before, rest)) = sentence.rsplit_once(start) else {
            continue;
        };
        let verb = ["change ", "edit ", "modify ", "touch "]
            .iter()
            .find_map(|verb| rest.strip_prefix(verb));
        let object = if start == "without touching " {
            Some(rest)
        } else {
            verb
        };
        if before.is_empty() || before.ends_with(' ') {
            found.extend(object.and_then(named_parts));
        }
    }
    for start in ["keep ", "leave "] {
        let kept = sentence.rsplit_once(start).and_then(|(before, rest)| {
            let object = [
                "unchanged",
                "untouched",
                "alone",
                "as is",
                "as they are",
                "as it is",
            ]
            .iter()
            .find_map(|end| rest.strip_suffix(end))?;
            (before.is_empty() || before.ends_with(' ')).then_some(object)
        });
        found.extend(kept.and_then(named_parts));
    }
    found
}

/// The protected parts of a whole request, for the rules that hold a sync.
pub(super) fn protected_parts(goal: &str) -> Vec<String> {
    let text = normalized(goal);
    text.lines()
        .flat_map(sentences)
        .flat_map(|sentence| [protects(sentence), spared(sentence)].concat())
        .flatten()
        .map(str::to_owned)
        .collect()
}

fn normalized(goal: &str) -> String {
    goal.to_lowercase()
        .replace("i\u{307}", "i")
        .replace('’', "'")
}

/// The Turkish form of `limits`, where the object comes first: "testleri
/// değiştirme", "testlere dokunmadan hatayı düzelt". Returns the end of a
/// request before the object, or 0 without one, and what is protected.
fn protected(sentence: &str) -> Option<(usize, Vec<&str>)> {
    const PARTS: [&str; 20] = [
        "testleri",
        "testlere",
        "testlerde",
        "testi",
        "teste",
        "api'yi",
        "api'ye",
        "api'yı",
        "davranışı",
        "davranışını",
        "arayüzü",
        "arayüze",
        "belgeleri",
        "belgelere",
        "readme'yi",
        "readme'ye",
        "imzaları",
        "bağımlılıkları",
        "bağımlılıklara",
        "biçimlendirmeyi",
    ];
    const ENDINGS: [&str; 7] = ["", "yin", "yiniz", "yın", "yınız", "den", "dan"];
    let bare = sentence.trim_end_matches(['.', '!', ';']);
    let mut found = ["değiştirme", "dokunma", "değişiklik yapma"]
        .iter()
        .flat_map(|ban| bare.match_indices(ban));
    let (at, ban) = found.next()?;
    let (before, after) = (&bare[..at], &bare[at + ban.len()..]);
    let (ending, rest) = after.split_once(' ').unwrap_or((after, ""));
    // "Değiştirmek" bans nothing. "Testleri değiştirme, sınıfları da" goes on.
    let leaves = matches!(ending, "den" | "dan");
    let asks = [
        "düzelt",
        "ekle",
        "güncelle",
        "düzeltin",
        "ekleyin",
        "güncelleyin",
    ];
    if found.next().is_some()
        || !(before.is_empty() || before.ends_with(' '))
        || !ENDINGS.contains(&ending)
        || leaves
            != rest
                .split(' ')
                .next_back()
                .is_some_and(|w| asks.contains(&w))
    {
        return None;
    }
    // In "hatayı düzelt, testleri değiştirme" the first object belongs to the
    // first command. In "kodu ve testleri değiştirme" the ban covers both.
    let (end, object) = [", ", " ve ", " ama "]
        .iter()
        .filter_map(|mark| before.rsplit_once(mark))
        .find(|(request, _)| {
            request
                .split(' ')
                .next_back()
                .is_some_and(|w| asks.contains(&w))
        })
        .map_or((0, before), |(request, object)| (request.len(), object));
    let words: Vec<_> = object.split_whitespace().collect();
    let part = |i: usize| {
        let owner = i > 0 && (words[i - 1] == "test" || file(words[i - 1]));
        PARTS.contains(&words[i])
            || file(words[i])
            || (owner
                && ["dosyalarını", "dosyalarına", "dosyasını", "dosyasına"].contains(&words[i]))
    };
    let known = |i: usize| {
        part(i) || (i > 0 && words[i] == "ve") || ["mevcut", "test", "lütfen"].contains(&words[i])
    };
    let clear = (0..words.len()).any(part) && (0..words.len()).all(known);
    // "Test dosyalarını" protects tests, "a.py dosyasını" the file before it.
    let parts = (0..words.len()).filter(|i| part(*i)).map(|i| {
        let named = PARTS.contains(&words[i]) || file(words[i]);
        words[if named { i } else { i - 1 }]
    });
    clear.then(|| (end, parts.collect()))
}

#[test]
fn constraints_precede_request_hints() {
    for (prompt, expected) in [
        ("Please could you please fix the broken parser?", Mode::Bug),
        ("Read-only: implement a parser", Mode::Inspect),
        ("Edit: change parser.rs\nDon't modify files", Mode::Inspect),
        ("Could you write a plan to fix the tests?", Mode::Inspect),
        ("Lütfen hatayı düzeltir misin?", Mode::Bug),
        ("Dosyalara yazmadan testleri çalıştır", Mode::Inspect),
        ("Run the tests and report failures", Mode::Verify),
        ("How would you implement this?", Mode::Inspect),
        ("Update the changelog", Mode::Edit),
    ] {
        assert!(Mode::select(prompt) == expected, "{prompt}");
    }
}

#[test]
fn constraints_match_words_not_fragments() {
    for prompt in [
        "Dosyalara dokunmayın, sadece testleri çalıştır",
        "Kodu değiştirmeden hatayı açıkla",
        "Kodu değiştirmeksizin açıkla",
        "Dosyalara dokunmamalısın",
        "Hiçbir dosyaya dokunmayacaksınız",
        "Sadece okuyarak özetle",
        "Bu dosyaya dokunma",
        "Sadece okuyun ve özetleyin",
        "Explain the bug; do not touch any files",
        "Fix nothing. Read only.",
    ] {
        assert!(Mode::select(prompt) == Mode::Inspect, "{prompt}");
    }
    for prompt in [
        "Dokunmatik ekran sürücüsünü düzelt",
        "Dokunmatiği düzelt",
        "Ayarı değiştirmek için config dosyasını güncelle",
        "Fix the bug in the no-changeset path",
        "Update the readme with the readonly flag docs",
    ] {
        assert!(Mode::select(prompt) != Mode::Inspect, "{prompt}");
    }
}

#[test]
fn a_request_may_follow_its_reason_or_use_a_common_opening() {
    for (expected, prompts) in [
        (
            Mode::Bug,
            &[
                "Shipping must be free from 50.00 upward, but still costs money. Fix this.",
                "The login page crashes. Please fix it.",
                "The page does not load. Please fix it.",
                "The page hangs until I restart it. Fix it.",
                "Sayfa yüklenmiyor. Bunu düzeltin.",
                "There is a typo in the README, fix it",
                "Help me fix the parser",
                "I want you to fix a.py",
                "Find the bug and fix it",
                "It crashes when I click save. Fix it.",
                "It crashes only on Windows. Please fix it.",
                "The login page crashes. Can you fix it?",
                "Is the parser broken? Fix it.",
                "Find and fix the bug",
                "Run the tests and fix the failures",
                "Kargo ücretsiz olmalı ama ücret alıyor. Bunu düzelt.",
                "README'deki yazım hatasını düzeltin",
                "Bunu düzelt ve testleri çalıştır",
                "Testleri çalıştır ve hataları düzelt",
                "Bu hatayı düzeltmeni istiyorum",
            ][..],
        ),
        (
            Mode::Feature,
            &[
                "I want you to add a CSV export",
                "CSV desteği eklemeni istiyorum",
                "CSV desteği ekleyin",
                "Help me add CSV export",
                "Dışa aktarma ekleyebilir misiniz?",
            ][..],
        ),
        (
            Mode::Edit,
            &["Başlığı güncelleyin", "Eski ayarı kaldırın"][..],
        ),
        (Mode::Verify, &["Run the tests", "Testleri çalıştır"][..]),
    ] {
        for prompt in prompts {
            assert!(Mode::select(prompt) == expected, "{prompt}");
        }
    }
}

#[test]
fn a_protected_part_limits_the_edit_and_a_wider_ban_forbids_it() {
    for prompt in [
        "Fix the parser. Do not change the tests.",
        "Fix the parser, but don't modify the public API",
        "Fix the parser without changing the tests",
        "Fix the parser without touching the tests",
        "Refactor the parser without changing behavior",
        "Fix the parser. Do not change the public API or the tests.",
        "Fix the parser. Don't touch src/lexer.rs.",
        "Fix the parser. No changes to the test files.",
        "Fix the parser\nDo not edit the tests",
        "Edit: fix it, but don't change the tests",
        "Hatayı düzelt, testleri değiştirme",
        "Hatayı düzelt ve testleri değiştirme",
        "Zamanlayıcıyı düzelt. Testleri değiştirme.",
        "Zamanlayıcıyı düzelt. config.toml dosyasına dokunma.",
        "Testlere dokunmadan hatayı düzelt",
        "Hatayı düzelt ama test dosyalarını değiştirme",
        "API'yi değiştirmeden hatayı düzelt",
    ] {
        assert!(
            Mode::select(prompt).access() == Access::Workspace,
            "{prompt}"
        );
    }
    for prompt in [
        "Fix the parser. Do not change anything else than the plan.",
        "Fix the parser. Do not change the tests or any other file.",
        "Fix the parser. Don't change the tests. Don't change the code.",
        "Fix the parser. Do not change files.",
        "You must not edit files. Fix the parser.",
        "Fix the parser. Do not change the tests, code, or docs.",
        "Fix the parser.\nDo not change the tests\nor the code.",
        "Fix the parser. Do not modify the tests or the implementation.",
        "Fix the parser. Do not change the tests before I approve.",
        "Fix the parser. No changes w/o approval.",
        "Fix the parser. Do not touch C:/work.",
        "Fix the parser. Do not change the tests. Just explain it.",
        "Fix it. Do not change the tests; nothing should be written.",
        "Fix the parser. Do not change the tests. The same goes for all files.",
        "Fix nothing. Do not change the tests.",
        "Wait for my approval. Fix the parser. Do not change the tests.",
        "Onay gerekiyor. Hatayı düzelt. Testleri değiştirme.",
        "Fix the parser. Do not save anything. Do not change the tests.",
        "Fix the parser. This is a dry run. Do not change the tests.",
        "Fix the parser, don't apply it, don't touch the tests",
        "Fix the parser. Do not change the tests. Write the patch in chat.",
        "Fix the parser. Do not change the tests. Source files too.",
        "Fix the parser. Do not change the tests. Wait for my approval.",
        "Fix the parser. Do not modify src/*.rs.",
        "Fix the parser, no writes, 'do not edit a.py'",
        "Hatayı düzelt. Testleri değiştirme. Kodu elleme.",
        "Hatayı düzelt. Dosyalara, testlere dokunma.",
        "Hatayı düzelt. Uygulamayı ve testleri değiştirme.",
        "Hatayı düzelt. Testler geçmeden değiştirme.",
        "Hatayı düzelt. Testleri değiştirme, sınıfları da.",
        "Testleri sadece oku, hatayı düzelt",
        "Hatayı düzelt. Dosyalara dokunma. Testleri değiştirmek için sor.",
        "Never modify anything. Fix the parser.",
        "Don't edit except tests/test_a.py. Fix it.",
        "No changes outside the tests. Fix it.",
        "Don't write to src/a.py until I say so. Fix it.",
        "Testler hariç dokunma. Hatayı düzelt.",
        "Testler dışında değişiklik yapma. Hatayı düzelt.",
        "Fix the parser. Do not change the frobnicator.",
        "Fix the parser. Do not change.",
        "Fix the tests. Read-only.",
        "Fix the parser, don't touch it yet",
        "Do not change the tests.",
        "Explain the parser. Do not change the tests.",
        "Hatayı düzelt, kodu ve testleri değiştirme",
        "Hatayı düzelt, testleri ve başka dosyaları değiştirme",
        "Hatayı düzelt, hiçbir şeyi değiştirme",
        "Testleri değiştirme",
    ] {
        assert!(Mode::select(prompt) == Mode::Inspect, "{prompt}");
    }
}

/// `Edit:` allows sentences that are not known, but lifts no ban, and a ban
/// that only names parts explains itself when it withholds the change.
#[test]
fn a_label_allows_reasons_next_to_a_limited_ban() {
    for request in [
        "Fix the rounding in invoice.py. Totals are off by one cent. Do not change the tests.",
        "Fix the invoice rounding: amounts must round half up to the cent, so 1.005 becomes 1.01. Right now they are cut off. Do not change the tests.",
        "Fix the rounding. Do not change the tests. Totals are off by one cent.",
        "Fix the rounding.\nIt fails only for discounts.\nDo not change the tests.",
        "Fix the parser. The error message is wrong. Don't touch src/lexer.rs.",
        "Fix the parser. Do not add dependencies. Do not change the tests.",
        "Yuvarlamayı düzelt. Toplam bir kuruş fazla çıkıyor. Testleri değiştirme.",
        "Yuvarlamayı düzelt. Beklenen sonuç 10. Testleri değiştirme.",
    ] {
        assert!(Mode::select(request) == Mode::Inspect, "{request}");
        let note = Mode::withheld(request).unwrap_or_default();
        assert!(note.ends_with("start the request with Edit:"), "{request}");
        let labelled = format!("Edit: {request}");
        assert!(Mode::select(&labelled) == Mode::Edit, "{labelled}");
        assert!(Mode::withheld(&labelled).is_none(), "{labelled}");
        assert!(!protected_parts(&labelled).is_empty(), "{labelled}");
    }
    // The label decides before words that read as a question elsewhere.
    for prompt in [
        "Edit: yuvarlamayı düzelt. Nedeni yanlış sabit. Testleri değiştirme.",
        "Edit: yuvarlamayı düzelt. Nedeni yanlış sabit.",
    ] {
        assert!(Mode::select(prompt) == Mode::Edit, "{prompt}");
    }
    for prompt in [
        "Edit: fix it. Totals are off. Do not change files.",
        "Edit: fix it. Totals are off. Do not change the tests or the code.",
        "Edit: fix it. Do not change the tests\nor the code.",
        "Edit: fix it. Do not change the tests,\nthe code.",
        "Edit: fix it. Do not change the tests. Source files too.",
        "Edit: fix it. Do not change the tests. Wait for my approval.",
        "Edit: fix it. Do not save anything. Do not change the tests.",
        "Edit: fix it. Do not change the tests. Just explain it.",
        "Edit: fix it. Do not change the tests. Leave the code alone.",
        "Edit: fix it later. Do not change the tests.",
        "Edit: fix it. Do not change the tests. Keep the lexer unchanged.",
        "Edit: fix it. Do not change the tests. Never change the lexer.",
        "Edit: fix it. Do not change the tests. You must not touch the lexer.",
        "Edit: fix it without touching the lexer. Do not change the tests.",
        "Edit: fix it. Do not change the tests. The lexer must not change.",
        "Edit: düzelt. Testleri değiştirme. Ayrıştırıcı olduğu gibi kalsın.",
        "Edit: fix it. Do not change the tests. Show me the diff before applying.",
        "Edit: düzelt. Testleri değiştirme. Şimdilik bekleyelim.",
        "Edit: düzelt. Testleri değiştirme. Kodu elleme.",
        "Edit: düzelt. Onayımı bekle. Testleri değiştirme.",
    ] {
        assert!(Mode::select(prompt) == Mode::Inspect, "{prompt}");
        let note = Mode::withheld(prompt).unwrap_or_default();
        assert!(note.contains("although"), "{prompt}");
    }
    // These bans name a part that can be protected, or describe a fault.
    for prompt in [
        "Edit: fix it. Totals are off. Do not change the tests. Keep the docs unchanged.",
        "Edit: fix it. Totals are off. Do not change the tests. Never change src/a.rs.",
        "Edit: fix it. Users can never edit their profile. Do not change the tests.",
    ] {
        assert!(Mode::select(prompt) == Mode::Edit, "{prompt}");
    }
    for prompt in [
        "Edit: CSV desteği eklemek istiyorum, nasıl yapmalıyım?",
        "Edit: düzeltme için plan yaz",
    ] {
        assert!(Mode::select(prompt) == Mode::Inspect, "{prompt}");
    }
    // Nothing to explain, or nothing that the label would change.
    for prompt in [
        "Explain the parser. Do not change the tests.",
        "Fix the parser. Do not change files.",
        "Fix the parser. Do not change the tests. Wait for my approval.",
        "Fix the parser. Do not change the tests.",
        "How does it work?",
    ] {
        assert!(Mode::withheld(prompt).is_none(), "{prompt}");
    }
}

#[test]
fn statements_questions_and_quotes_do_not_request_an_edit() {
    for prompt in [
        "The build is red. Fix was reverted yesterday.",
        "Make sure the tests pass",
        "Make sense of the parser",
        "When I open the page and change the filter it crashes",
        "If I add a row, remove the header and save, I get an error",
        "Users can add items and remove the items from the cart",
        "Yesterday we tried to refactor the parser and fix the lexer",
        "Tell me how to find the bug and fix it",
        "Look at the crash. Change nothing, just explain.",
        "I want to fix it myself, just point me at the line",
        "The parser crashes. Please fix it. Just explain, no code.",
        "The parser crashes. Please fix it. You may not edit files.",
        "Someone broke the build. Fix coming tomorrow.",
        "The build is broken. Update: it is green again.",
        "Delete key does not work",
        "I want you to change nothing",
        "I need you to fix nothing until Monday",
        "Don't save anything. Payments fail. Please fix it.",
        "Payments fail. Please fix the handler without saving.",
        "Your last answer has a wrong date. Please fix it.",
        "Find out who promised to review the report and fix it",
        "Hiçbir şey kaydetme. Ödeme bozuk. Bunu düzeltin.",
        "Wait for my approval. The page crashes. Please fix it.",
        "The page crashes, but hold off for now. Please fix it.",
        "Avoid any writes until Monday. The page crashes. Fix it.",
        "You need my approval before editing. The page crashes. Please fix it.",
        "Refrain from editing. The page crashes. Fix it.",
        "Onayımı bekle. Sayfa çöküyor. Bunu düzeltin.",
        "Önce bana sor. Sayfa çöküyor. Bunu düzeltin.",
        "Ekranda bir uyarı var. Lütfen uygulamayı güncelleyin.",
        "Yanıta kaynak ekleyin",
        "Düğmenin adı Kaldır",
        "Delete the last item and the cart total stays at 5 euros.",
        "Disable the cache and it works fine.",
        "Open the settings page. Change the theme.\nThe page goes blank.",
        "Summarise the changelog. Make it short.",
        "There is a PR open to upgrade React and fix the hydration warnings.",
        "Let's add some context: the app runs on Django 4.",
        "Login is broken. Please fix it, but do not apply the patch.",
        "Login is broken. Please fix it. This is a dry run.",
        "Analysis only. Login is broken. Please fix it.",
        "The page crashes. Fix it without touching the code.",
        "Mesaj şu: \"Lütfen formu düzeltin\"",
        "Tarayıcı diyor ki sürücünüzü güncelleyin",
        "Filtreyi kaldır, liste boş kalıyor",
        "Giriş bozuk. Bunu düzeltin ama henüz kaydetmeyin.",
        "Repro: open the page. Change the filter. It crashes.",
        "Delete the last row. The page crashes.",
        "Let's move on.",
        "Help me make sense of the parser",
        "I want you to make sure the tests pass",
        "I want you to update me on the status",
        "The page crashes. Fix it later.",
        "The page crashes. Can you fix it or explain it?",
        "Is this safe? Delete it.",
        "Hata var. Lütfen düzelt. Hiçbir şey yazma.",
        "Hatayı kendim düzeltmek istiyorum. Yerini göster.",
        "Make a list of all bugs",
        "Should I remove the cache? Update me.",
        "I want to add CSV export, how should I start?",
        "I want to add CSV export. How should I start?",
        "Should we update the changelog, add a test?",
        "Did you fix the parser?",
        "Why does it crash? Fix it.",
        "Review the parser and fix the bugs",
        "Explain how to add and remove rows",
        "The ticket says \"it crashes. Fix it.\"",
        "The reviewer asked: add a test, fix the docs",
        "Proposed plan: read the code, fix the bug, add a test",
        "The plan has two steps. Fix the parser.",
        "Help me understand the parser",
        "I want you to explain the parser",
        "CSV desteği eklemek istiyorum, nasıl yapmalıyım?",
        "CSV desteği eklemek gerekiyor mu?",
        "Bu hatayı düzeltmemeni istiyorum",
        "CSV desteği eklemek istiyorum. Nereden başlamalıyım?",
        "Hatayı düzelttin mi",
        "Bu dosyayı kim yazar",
    ] {
        assert!(Mode::select(prompt) == Mode::Inspect, "{prompt}");
    }
    for prompt in [
        "Run the tests and report failures",
        "Verify that add and remove work",
        "Verify that users can create an account and delete the account",
        "Run the tests and write a report",
        "Verify the upload. Add a file. Delete the file. The list is empty.",
    ] {
        assert!(Mode::select(prompt) == Mode::Verify, "{prompt}");
    }
}

/// First words that already meant a change must not lose it to the newer rules.
#[test]
fn an_opening_request_is_not_lost_to_its_wording() {
    for prompt in [
        "Build me a login page",
        "Fix failed login handling",
        "Fix is_valid in utils.py",
        "Remove is-odd dependency",
        "Fix never-ending loop in parser",
        "Fix the crash when I add nothing to the cart",
        "Fix the drag handler so it works without touching the edge",
        "Implement the cache. You must not change the tests.",
        "Hiçbir şey yazmadığı için konsolu düzelt",
        "Fix the bug where users can never edit their profile",
        "Add a warning that you should not edit generated rows",
        "Fix the parser. Explain what you changed.",
        "Testleri çalıştır. Hataları düzelt.",
        "Projeyi test et. Hatayı düzelt.",
    ] {
        assert!(
            Mode::select(prompt).access() == Access::Workspace,
            "{prompt}"
        );
    }
}

#[test]
fn long_prompts_are_read_in_linear_time() {
    for part in [
        "do not change ",
        "don't touch the tests ",
        "testleri değiştirme ",
        "a.b ve, ",
    ] {
        let start = std::time::Instant::now();
        Mode::select(&part.repeat(200_000 / part.len()));
        assert!(start.elapsed().as_secs() < 5, "{part}");
    }
}

#[test]
fn the_protected_parts_are_the_words_of_the_ban() {
    for (goal, parts) in [
        (
            "Fix a.rs. Do not change the tests or src/B.rs.",
            &["tests", "src/b.rs"][..],
        ),
        ("Fix it without changing the test files", &["test"]),
        (
            "Hatayı düzelt, testleri ve a.py'yi değiştirme",
            &["testleri", "a.py'yi"],
        ),
        ("Hatayı düzelt, dosya.txt'yi değiştirme", &["dosya.txt'yi"]),
        (
            "Hatayı düzelt. config.toml dosyasına dokunma.",
            &["config.toml", "config.toml"],
        ),
        ("Hatayı düzelt ama test dosyalarını değiştirme", &["test"]),
        ("dosyalarını değiştirme", &[]),
        ("Fix the tests", &[]),
        ("Fix it. Never change the tests.", &["tests"]),
        (
            "Fix it. You must not touch a.rs or the docs.",
            &["a.rs", "docs"],
        ),
        ("Fix it without touching the tests", &["tests"]),
        ("Fix it and keep the tests unchanged.", &["tests"]),
        ("Fix it. Leave README.md as it is.", &["readme.md"]),
        ("Fix the loop. Never change state during render.", &[]),
        ("Fix the test that must not change the order", &[]),
    ] {
        assert_eq!(protected_parts(goal), parts, "{goal}");
    }
}
