#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Interface {
    Terminal,
    Exec,
    Editor,
    EditorWithoutForms,
    Agent,
    #[default]
    Other,
}

impl Interface {
    pub(crate) fn describe(self) -> &'static str {
        match self {
            Self::Terminal => {
                "the interactive terminal. The user watches the work live and sees each call as one line with a short excerpt of its result, so say in your reply what matters in a result."
            }
            Self::Exec => {
                "plif exec, a single run without a screen. Everything you write goes to standard output, often into a script or a file, so write the answer and nothing around it. Nobody can reply, approve or choose."
            }
            Self::Editor => {
                "a code editor connected over ACP. The user sees your text, each call and its diff inside the editor. You read files from disk, so edits they have not saved are invisible to you."
            }
            Self::EditorWithoutForms => {
                "a code editor connected over ACP. The user sees your text, each call and its diff inside the editor. You read files from disk, so edits they have not saved are invisible to you. It cannot show a form with questions, so put a question into your reply."
            }
            Self::Agent => {
                "a Plif workflow, in which you are one of the agents. session_state says what is yours, who reads you and how to report."
            }
            Self::Other => {
                "a Plif window. The user watches the work live, so say in your reply what matters in a result."
            }
        }
    }

    pub(crate) fn switch_mode(self) -> &'static str {
        match self {
            Self::Terminal => "with Shift+Tab or /permissions",
            Self::Exec => "by running plif exec again with --permission-mode auto",
            Self::Editor | Self::EditorWithoutForms => {
                "with the mode selector of the editor, except that a session opened in Read Only stays there"
            }
            Self::Agent => "for the main conversation, which every agent follows",
            Self::Other => "with the permission mode control of the window",
        }
    }

    pub(crate) fn after_a_pause(self) -> &'static str {
        match self {
            Self::Exec => {
                "Allow the step with a rule in ~/.plif/config.toml, or take it out of the task."
            }
            Self::Editor | Self::EditorWithoutForms | Self::Agent => {
                "Read what was refused, then say how to go on."
            }
            Self::Terminal | Self::Other => {
                "Review the request and /permissions before continuing."
            }
        }
    }

    pub(crate) fn attaches_skills(self) -> bool {
        matches!(self, Self::Terminal | Self::Other)
    }

    pub(crate) fn shows_questions(self) -> bool {
        !matches!(self, Self::Exec | Self::EditorWithoutForms | Self::Agent)
    }
}
