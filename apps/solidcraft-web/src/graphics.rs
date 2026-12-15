//! Terminal graphics failure shared by the browser API and its independent monitor.
pub struct Requests<T> {
    pub pending: Vec<T>,
    pub stopped: Option<String>,
}

impl<T> Default for Requests<T> {
    fn default() -> Self {
        Self { pending: Vec::new(), stopped: None }
    }
}

impl<T> Requests<T> {
    pub fn stop(&mut self, reason: &str) -> Vec<T> {
        self.stopped.get_or_insert_with(|| format!("Graphics stopped: {reason}. Reload the page."));
        std::mem::take(&mut self.pending)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn stopped_loop_releases_pending_replies_and_keeps_first_error() {
        let (send, receive) = std::sync::mpsc::channel();
        let mut requests = super::Requests { pending: vec![send], stopped: None };
        for reply in requests.stop("device lost") {
            reply.send(Err::<(), _>(requests.stopped.clone().unwrap())).unwrap();
        }
        assert_eq!(receive.recv().unwrap(), Err("Graphics stopped: device lost. Reload the page.".to_owned()));
        assert!(requests.stop("later panic").is_empty());
        assert_eq!(requests.stopped.as_deref(), Some("Graphics stopped: device lost. Reload the page."));
    }
}
