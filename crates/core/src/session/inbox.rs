use std::collections::VecDeque;

use plif_tools::TaskNotice;
use tokio::sync::mpsc;

use crate::workflow::Mail;

pub(crate) enum Item {
    Task(TaskNotice),
    Mail(Mail),
}

pub(crate) struct Inbox {
    tasks: mpsc::Receiver<TaskNotice>,
    mail: mpsc::UnboundedReceiver<Mail>,
    ahead: VecDeque<Item>,
}

impl Inbox {
    pub(crate) fn of_the_main(tasks: mpsc::Receiver<TaskNotice>) -> Self {
        Self {
            tasks,
            mail: mpsc::unbounded_channel().1,
            ahead: VecDeque::new(),
        }
    }

    pub(crate) fn of_an_agent(mail: mpsc::UnboundedReceiver<Mail>) -> Self {
        Self {
            tasks: mpsc::channel(1).1,
            mail,
            ahead: VecDeque::new(),
        }
    }

    pub(crate) fn listen_to(&mut self, tasks: mpsc::Receiver<TaskNotice>) {
        self.tasks = tasks;
    }

    pub(crate) fn len(&self) -> usize {
        self.ahead.len() + self.tasks.len() + self.mail.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub(crate) async fn arrived(&mut self) {
        if !self.ahead.is_empty() {
            return;
        }
        let item = tokio::select! {
            Some(task) = self.tasks.recv() => Item::Task(task),
            Some(mail) = self.mail.recv() => Item::Mail(mail),
            else => std::future::pending().await,
        };
        self.ahead.push_back(item);
    }

    pub(crate) fn next(&mut self) -> Option<Item> {
        self.ahead
            .pop_front()
            .or_else(|| self.tasks.try_recv().ok().map(Item::Task))
            .or_else(|| self.mail.try_recv().ok().map(Item::Mail))
    }

    pub(crate) async fn mail(&mut self) -> Option<Mail> {
        while let Some(item) = self.ahead.pop_front() {
            if let Item::Mail(mail) = item {
                return Some(mail);
            }
        }
        self.mail.recv().await
    }

    pub(crate) fn discard_mail(&mut self) {
        self.ahead.retain(|item| matches!(item, Item::Task(_)));
        while self.mail.try_recv().is_ok() {}
    }
}
