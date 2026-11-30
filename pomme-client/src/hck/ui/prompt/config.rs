#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NumericBase {
    #[default]
    Decimal,
    Hexadecimal,
}

impl NumericBase {
    pub const fn radix(self) -> u32 {
        match self {
            Self::Decimal => 10,
            Self::Hexadecimal => 16,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct NumericPromptOptions {
    pub number_base: NumericBase,
}

#[derive(Debug, Clone)]
pub struct StringPromptOptions {
    pub match_list: Vec<String>,
    pub is_fuzzy: bool,
    pub is_case_sensitive: bool,
    pub accept_not_matched: bool,
    pub auto_select_first: bool,
}

impl Default for StringPromptOptions {
    fn default() -> Self {
        Self {
            match_list: Vec::new(),
            is_fuzzy: false,
            is_case_sensitive: false,
            accept_not_matched: true,
            auto_select_first: false,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub enum PromptInputConfig {
    #[default]
    Auto,
    Numeric(NumericPromptOptions),
    String(StringPromptOptions),
}

#[derive(Debug, Clone)]
pub struct PromptConfig {
    pub show_hints: bool,
    pub input: PromptInputConfig,
}

impl Default for PromptConfig {
    fn default() -> Self {
        Self {
            show_hints: false,
            input: PromptInputConfig::Auto,
        }
    }
}

impl PromptConfig {
    pub const fn decimal() -> Self {
        Self {
            show_hints: false,
            input: PromptInputConfig::Numeric(NumericPromptOptions {
                number_base: NumericBase::Decimal,
            }),
        }
    }

    pub const fn hexadecimal() -> Self {
        Self {
            show_hints: false,
            input: PromptInputConfig::Numeric(NumericPromptOptions {
                number_base: NumericBase::Hexadecimal,
            }),
        }
    }

    pub const fn with_hints(mut self, show: bool) -> Self {
        self.show_hints = show;
        self
    }
}
