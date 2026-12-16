//! 再生の順番（再生待ちの列）。画面の「再生」「次に再生」「シャッフル」「リピート」の決まりをここに置く。
//!
//! - 曲は id（ライブラリからの相対パス）で持つ。中身は知らない。
//! - シャッフルは、今の曲をそのままにして、残りの順番だけを混ぜる。切ると元の並びに戻る。
//! - リピートのオフでも、アルバムやプレイリストは最後まで続けて再生する（最後の曲のあとで止まる）。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

/// 再生待ちの列。次に起動したときに続きから再生できるよう、そのまま保存できる。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Queue {
    /// 入れた順の曲。
    items: Vec<String>,
    /// `items` と同じ並びで、「次に再生」で入れた曲か。
    next: Vec<bool>,
    /// 再生する順（`items` の添え字）。シャッフルのときは混ぜてある。
    order: Vec<usize>,
    /// 今の曲が `order` の何番目か。
    pos: usize,
    shuffle: bool,
    repeat: Repeat,
    seed: u64,
}

impl Queue {
    pub fn new(seed: u64) -> Self {
        Self {
            seed: seed | 1,
            ..Self::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn repeat(&self) -> Repeat {
        self.repeat
    }

    pub fn set_repeat(&mut self, r: Repeat) {
        self.repeat = r;
    }

    /// 今の曲が再生順の何番目か。
    pub fn position(&self) -> usize {
        self.pos
    }

    /// 再生順の `p` 番目を今の曲にする（先読みで進んだ位置を、聞こえている曲に戻すとき）。
    pub fn set_position(&mut self, p: usize) {
        if p < self.order.len() {
            self.pos = p;
        }
    }

    /// 今の曲。
    pub fn current(&self) -> Option<&str> {
        self.order
            .get(self.pos)
            .and_then(|&i| self.items.get(i))
            .map(String::as_str)
    }

    /// 再生する順に並べた曲（画面に出すとき用）。
    pub fn in_order(&self) -> Vec<&str> {
        self.order.iter().map(|&i| self.items[i].as_str()).collect()
    }

    /// 再生順の `p` 番目が「次に再生」で入れた曲か。
    pub fn is_next(&self, p: usize) -> bool {
        self.order.get(p).is_some_and(|&i| self.next[i])
    }

    /// 再生順の `p` 番目を列から外す。今の曲は外さない。外したら true。
    pub fn remove(&mut self, p: usize) -> bool {
        if p >= self.order.len() || p == self.pos {
            return false;
        }
        self.order.remove(p);
        if p < self.pos {
            self.pos -= 1;
        }
        true
    }

    /// 再生順の `from` 番目を `to` 番目へ動かす。今の曲より後ろの間だけで動かせる。動かしたら true。
    pub fn move_item(&mut self, from: usize, to: usize) -> bool {
        let n = self.order.len();
        if from == to || from <= self.pos || to <= self.pos || from >= n || to >= n {
            return false;
        }
        let i = self.order.remove(from);
        self.order.insert(to, i);
        true
    }

    /// 列を置き換えて、`start` 番目の曲から再生する。
    pub fn play(&mut self, ids: Vec<String>, start: usize) {
        let start = start.min(ids.len().saturating_sub(1));
        self.items = ids;
        self.next = vec![false; self.items.len()];
        self.order = (0..self.items.len()).collect();
        self.pos = start;
        if self.shuffle {
            self.mix_after_current();
        }
    }

    /// 今の曲のすぐあとに入れる。列が空なら、それを列にする（再生はしない）。
    pub fn play_next(&mut self, ids: Vec<String>) {
        if self.items.is_empty() {
            self.play(ids, 0);
            return;
        }
        let base = self.items.len();
        let n = ids.len();
        self.items.extend(ids);
        self.next.resize(self.items.len(), true);
        let at = (self.pos + 1).min(self.order.len());
        self.order.splice(at..at, base..base + n);
    }

    /// 列の最後に足す（自動再生の曲）。
    pub fn append(&mut self, ids: Vec<String>) {
        let base = self.items.len();
        let n = ids.len();
        self.items.extend(ids);
        self.next.resize(self.items.len(), false);
        self.order.extend(base..base + n);
    }

    /// シャッフルを切り替える。今の曲はそのまま。
    pub fn set_shuffle(&mut self, on: bool) {
        if on == self.shuffle {
            return;
        }
        self.shuffle = on;
        if self.order.is_empty() {
            return;
        }
        // 今の曲はそのまま。「次に再生」で入れた曲は、どちらのときも今の曲のすぐあとに入れた順で残す。
        // 外した曲は戻さない（今の列にある曲だけを並べ直す）。
        let cur = self.order[self.pos];
        let (mut next, mut others): (Vec<usize>, Vec<usize>) = self
            .order
            .iter()
            .copied()
            .filter(|&i| i != cur)
            .partition(|&i| self.next[i]);
        next.sort_unstable();
        others.sort_unstable();
        if on {
            // 今の曲を先頭に、次に再生の曲、残りは混ぜる。
            self.order = vec![cur];
            self.order.append(&mut next);
            let from = self.order.len();
            self.order.append(&mut others);
            self.mix_from(from);
            self.pos = 0;
        } else {
            // 元の並びに戻す。今の曲より前の曲は前に、あとの曲はあとに。
            let before: Vec<usize> = others.iter().copied().filter(|&i| i < cur).collect();
            let after: Vec<usize> = others.iter().copied().filter(|&i| i > cur).collect();
            self.pos = before.len();
            self.order = before;
            self.order.push(cur);
            self.order.append(&mut next);
            self.order.extend(after);
        }
    }

    /// 曲が終わったときの次の曲。`None` なら止まる。
    pub fn advance(&mut self) -> Option<&str> {
        match self.repeat {
            Repeat::One => {}
            _ => self.step_forward(self.repeat == Repeat::All)?,
        }
        self.current()
    }

    /// 「次の曲」のボタン。リピート1曲でも次へ進む。最後の曲では、リピートがオフなら止まる。
    pub fn skip_forward(&mut self) -> Option<&str> {
        self.step_forward(self.repeat != Repeat::Off)?;
        self.current()
    }

    /// 「前の曲」のボタン。最初の曲では、リピートがオフなら最初の曲のまま。
    pub fn skip_back(&mut self) -> Option<&str> {
        if self.order.is_empty() {
            return None;
        }
        if self.pos > 0 {
            self.pos -= 1;
        } else if self.repeat != Repeat::Off {
            self.pos = self.order.len() - 1;
        }
        self.current()
    }

    /// 次に再生する曲を見るだけ（先に読み込んでおくため）。
    pub fn peek_after(&self) -> Option<&str> {
        let next = match self.repeat {
            Repeat::One => self.pos,
            Repeat::All if self.pos + 1 >= self.order.len() => 0,
            _ => self.pos + 1,
        };
        self.order
            .get(next)
            .and_then(|&i| self.items.get(i))
            .map(String::as_str)
    }

    fn step_forward(&mut self, wrap: bool) -> Option<()> {
        if self.order.is_empty() {
            return None;
        }
        if self.pos + 1 < self.order.len() {
            self.pos += 1;
            Some(())
        } else if wrap {
            if self.shuffle {
                // 1周したら混ぜ直す（今の曲が続けて鳴らないよう、先頭には置かない）。
                let last = self.order[self.pos];
                self.pos = 0;
                self.mix_from(0);
                if self.order.len() > 1 && self.order[0] == last {
                    self.order.swap(0, 1);
                }
            } else {
                self.pos = 0;
            }
            Some(())
        } else {
            None
        }
    }

    fn mix_after_current(&mut self) {
        if self.order.is_empty() {
            return;
        }
        // 今の曲を先頭に移して、残りを混ぜる。
        let cur = self.order.remove(self.pos);
        self.order.insert(0, cur);
        self.pos = 0;
        self.mix_from(1);
    }

    /// `order[from..]` を混ぜる（Fisher–Yates）。
    fn mix_from(&mut self, from: usize) {
        let n = self.order.len();
        for i in (from + 1..n).rev() {
            let j = from + (self.rand() as usize) % (i - from + 1);
            self.order.swap(i, j);
        }
    }

    fn rand(&mut self) -> u64 {
        // xorshift64。再生の順番に使うだけなので、これで足りる。
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.seed = x;
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(n: usize) -> Vec<String> {
        (1..=n).map(|i| format!("t{i}")).collect()
    }

    #[test]
    fn plays_through_and_stops_without_repeat() {
        let mut q = Queue::new(7);
        q.play(ids(3), 1);
        assert_eq!(q.current(), Some("t2"));
        assert_eq!(q.advance(), Some("t3"));
        assert_eq!(q.advance(), None);
        assert_eq!(q.current(), Some("t3"));
    }

    #[test]
    fn repeat_all_wraps_and_repeat_one_stays() {
        let mut q = Queue::new(7);
        q.play(ids(2), 1);
        q.set_repeat(Repeat::All);
        assert_eq!(q.peek_after(), Some("t1"));
        assert_eq!(q.advance(), Some("t1"));
        q.set_repeat(Repeat::One);
        assert_eq!(q.peek_after(), Some("t1"));
        assert_eq!(q.advance(), Some("t1"));
        // ボタンの「次の曲」は1曲リピートでも進む。
        assert_eq!(q.skip_forward(), Some("t2"));
    }

    #[test]
    fn prev_stays_on_first_without_repeat() {
        let mut q = Queue::new(7);
        q.play(ids(3), 0);
        assert_eq!(q.skip_back(), Some("t1"));
        q.set_repeat(Repeat::All);
        assert_eq!(q.skip_back(), Some("t3"));
    }

    #[test]
    fn play_next_goes_right_after_current() {
        let mut q = Queue::new(7);
        q.play(ids(3), 0);
        q.play_next(vec!["x".into(), "y".into()]);
        assert_eq!(q.in_order(), ["t1", "x", "y", "t2", "t3"]);
        assert_eq!(q.advance(), Some("x"));
    }

    #[test]
    fn play_next_songs_are_marked_and_can_be_removed_or_moved() {
        let mut q = Queue::new(7);
        q.play(ids(3), 0);
        q.play_next(vec!["x".into()]);
        assert!(!q.is_next(0));
        assert!(q.is_next(1));
        assert!(!q.is_next(2));
        // 今の曲は外せない。後ろの曲は外せる。
        assert!(!q.remove(0));
        assert!(q.remove(2));
        assert_eq!(q.in_order(), ["t1", "x", "t3"]);
        // 今の曲より前へは動かせない。
        assert!(!q.move_item(2, 0));
        assert!(q.move_item(2, 1));
        assert_eq!(q.in_order(), ["t1", "t3", "x"]);
        assert_eq!(q.advance(), Some("t3"));
        // 再生し終えた曲を外すと、今の曲の位置がずれない。
        assert!(q.remove(0));
        assert_eq!(q.current(), Some("t3"));
        assert_eq!(q.in_order(), ["t3", "x"]);
    }

    #[test]
    fn play_next_on_empty_queue_becomes_the_queue() {
        let mut q = Queue::new(7);
        q.play_next(vec!["x".into()]);
        assert_eq!(q.current(), Some("x"));
    }

    #[test]
    fn shuffle_keeps_current_and_every_song_once() {
        let mut q = Queue::new(12345);
        q.play(ids(20), 5);
        q.set_shuffle(true);
        assert_eq!(q.current(), Some("t6"));
        let mut seen: Vec<&str> = q.in_order();
        assert_eq!(seen[0], "t6");
        seen.sort();
        let mut all = ids(20);
        all.sort();
        assert_eq!(seen, all);
        assert_ne!(q.in_order(), ids(20)); // 混ざっている（この種では）。
        // 2曲進めてから切ると、元の並びの今の曲の位置に戻る。
        q.advance();
        let now = q.current().unwrap().to_string();
        q.set_shuffle(false);
        assert_eq!(q.current(), Some(now.as_str()));
        assert_eq!(q.in_order(), ids(20));
        assert_eq!(
            q.advance().map(str::to_string),
            ids(20)
                .iter()
                .position(|s| *s == now)
                .and_then(|i| ids(20).get(i + 1).cloned())
        );
    }

    #[test]
    fn shuffle_repeat_all_reshuffles_without_repeating_the_last_song() {
        let mut q = Queue::new(99);
        q.play(ids(5), 0);
        q.set_shuffle(true);
        q.set_repeat(Repeat::All);
        for _ in 0..4 {
            q.advance();
        }
        let last = q.current().unwrap().to_string();
        let first_of_next_round = q.advance().unwrap().to_string();
        assert_ne!(last, first_of_next_round);
        assert_eq!(q.in_order().len(), 5);
    }

    #[test]
    fn shuffle_keeps_play_next_first_and_removed_songs_out() {
        let mut q = Queue::new(99);
        q.play(ids(10), 0);
        q.play_next(vec!["x".into(), "y".into()]);
        assert!(q.remove(5)); // t4 を外す（列は t1 x y t2 t3 t4 …）
        q.set_shuffle(true);
        assert_eq!(&q.in_order()[..3], ["t1", "x", "y"]);
        assert!(!q.in_order().contains(&"t4"));
        q.set_shuffle(false);
        assert_eq!(
            q.in_order(),
            [
                "t1", "x", "y", "t2", "t3", "t5", "t6", "t7", "t8", "t9", "t10"
            ]
        );
    }
}
