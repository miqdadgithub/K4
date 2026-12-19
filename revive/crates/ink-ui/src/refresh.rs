use k4_platform::Refresh;

/// Decides between partial and full e-ink refreshes.
pub struct RefreshPolicy {
    full_every: u32,
    partials: u32,
}

impl RefreshPolicy {
    /// `full_every == 0` disables automatic full refreshes.
    pub fn new(full_every: u32) -> Self {
        RefreshPolicy { full_every, partials: 0 }
    }

    /// Takes effect from the next decision; partials already counted still count.
    pub fn set_full_every(&mut self, full_every: u32) {
        self.full_every = full_every;
    }

    /// Full on the Nth decision (then the count restarts) or when forced; otherwise partial.
    pub fn decide(&mut self, force_full: bool) -> Refresh {
        self.partials += 1;
        if force_full || (self.full_every > 0 && self.partials >= self.full_every) {
            self.partials = 0;
            Refresh::Full
        } else {
            Refresh::Partial
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn full_refresh_every_n() { let mut p = RefreshPolicy::new(3); assert_eq!(p.decide(false), Refresh::Partial); assert_eq!(p.decide(false), Refresh::Partial); assert_eq!(p.decide(false), Refresh::Full); assert_eq!(p.decide(false), Refresh::Partial); }
    #[test] fn forced_full_resets_counter() { let mut p = RefreshPolicy::new(3); p.decide(false); assert_eq!(p.decide(true), Refresh::Full); assert_eq!(p.decide(false), Refresh::Partial); }
    #[test] fn changing_the_cadence_keeps_the_count() { let mut p = RefreshPolicy::new(8); p.decide(false); p.decide(false); p.set_full_every(3); assert_eq!(p.decide(false), Refresh::Full); assert_eq!(p.decide(false), Refresh::Partial); }
    #[test] fn zero_means_never_auto_full() { let mut p = RefreshPolicy::new(0); for _ in 0..50 { assert_eq!(p.decide(false), Refresh::Partial); } }
}
