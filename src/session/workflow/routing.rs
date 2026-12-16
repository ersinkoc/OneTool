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
        let text = goal
            .to_lowercase()
            .replace("i\u{307}", "i")
            .replace('’', "'");
        if Self::constrained(&Self::words(&text)) {
            return Self::Inspect;
        }
        // A pasted plan, example or acceptance criterion is not a request to edit.
        let first = text.trim().lines().next().unwrap_or_default();
        let request = Self::words(first);
        let mut action = request.as_str();
        let prefixes = ["please ", "can you ", "could you ", "would you ", "lütfen "];
        while let Some(rest) = prefixes.iter().find_map(|p| action.strip_prefix(p)) {
            action = rest;
        }
        Self::hint(action)
    }

    fn words(s: &str) -> String {
        s.split(|c: char| !c.is_alphanumeric() && c != '\'')
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn constrained(all: &str) -> bool {
        // Constraints apply even on subsequent lines, including after Edit:.
        [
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
            "dosyalara yazma",
            "dosya yazma",
            "yazmadan",
            "değişiklik yapmadan",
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
            "salt okunur",
            "sadece oku",
            "yalnızca oku",
            "değiştirme",
            "değişiklik yapma",
            "dokunma",
            "düzenleme yapma",
            "düzeltme yapma",
        ]
        .iter()
        .any(|constraint| all.contains(constraint))
    }

    fn hint(action: &str) -> Self {
        let verb = action.split_whitespace().next().unwrap_or_default();
        // Requesting a plan is not the same as asking to implement it.
        let asks_for_plan = matches!(verb, "create" | "write" | "build" | "make" | "draft")
            && action.split_whitespace().any(|word| word == "plan");
        if asks_for_plan
            || action.contains("planı yaz")
            || action.contains("plan oluştur")
            || action.contains("plan yaz")
        {
            return Self::Inspect;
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
                | "find"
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
            return Self::Inspect;
        }
        // Match requests, not mentions of verbs in questions or proposed plans.
        match verb {
            "verify" | "validate" | "doğrula" => return Self::Verify,
            "test" if !action.starts_with("test ekle") => return Self::Verify,
            "run"
                if action.starts_with("run tests")
                    || action.starts_with("run the tests")
                    || action.starts_with("run cargo test") =>
            {
                return Self::Verify;
            }
            "check" if action.starts_with("check that ") => return Self::Verify,
            "fix" | "debug" | "repair" => return Self::Bug,
            "implement" | "refactor" | "add" | "build" | "create" => return Self::Feature,
            "edit" | "update" | "change" | "replace" | "rename" | "revise" | "save" | "write"
            | "modify" | "continue" | "remove" => return Self::Edit,
            _ => (),
        }
        Self::trailing_action(action)
    }

    fn trailing_action(action: &str) -> Self {
        // Turkish requests usually put the action last, before an optional question particle.
        let mut tail = action.split_whitespace().rev();
        let mut last = tail.next().unwrap_or_default();
        if matches!(
            last,
            "misin" | "mısın" | "musun" | "müsün" | "misiniz" | "mısınız" | "musunuz" | "müsünüz"
        ) {
            last = tail.next().unwrap_or_default();
        }
        match last {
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
            _ => Self::Inspect,
        }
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
