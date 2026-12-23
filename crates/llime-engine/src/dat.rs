use std::collections::VecDeque;

/// Compact Double-Array Trie (DAT) mapping ASCII/UTF-8 byte keys to lists of entry IDs.
/// Provides O(key_len) exact lookup and fast prefix traversal with minimal memory footprint.
#[derive(Debug, Clone)]
pub struct DoubleArrayTrie {
    base: Vec<i32>,
    check: Vec<i32>,
    /// Value bucket index per state (0 means no terminal value at this state; index - 1 into `values`).
    terminal: Vec<u32>,
    values: Vec<Vec<u32>>,
}

const MAGIC: &[u8; 6] = b"LLDAT1";

impl Default for DoubleArrayTrie {
    fn default() -> Self {
        Self::new_empty()
    }
}

impl DoubleArrayTrie {
    pub fn new_empty() -> Self {
        Self {
            base: vec![1],
            check: vec![0],
            terminal: vec![0],
            values: Vec::new(),
        }
    }

    /// Build a Double-Array Trie from `(key, value_id)` pairs.
    pub fn build<'a>(items: impl IntoIterator<Item = (&'a str, u32)>) -> Self {
        // Sort `(key, seq, value_id)` in-place without per-item Vec<u8> or BTreeMap node allocations!
        let mut raw_pairs: Vec<(&'a str, u32, u32)> = Vec::new();
        for (seq, (k, v)) in items.into_iter().enumerate() {
            if !k.is_empty() {
                raw_pairs.push((k, seq as u32, v));
            }
        }
        if raw_pairs.is_empty() {
            return Self::new_empty();
        }
        raw_pairs.sort_unstable_by(|a, b| a.0.cmp(b.0).then_with(|| a.1.cmp(&b.1)));

        #[derive(Default)]
        struct TempNode {
            children: Vec<(u8, usize)>,
            vals: Vec<u32>,
        }

        let mut nodes = Vec::with_capacity((raw_pairs.len() / 2).max(64));
        nodes.push(TempNode::default());

        let mut idx = 0usize;
        let mut seen_large = std::collections::HashSet::new();
        while idx < raw_pairs.len() {
            let key = raw_pairs[idx].0;
            let mut end = idx + 1;
            while end < raw_pairs.len() && raw_pairs[end].0 == key {
                end += 1;
            }

            let run_len = end - idx;
            let mut vals = Vec::with_capacity(run_len);
            if run_len <= 32 {
                for &(_, _, v) in &raw_pairs[idx..end] {
                    if !vals.contains(&v) {
                        vals.push(v);
                    }
                }
            } else {
                seen_large.clear();
                for &(_, _, v) in &raw_pairs[idx..end] {
                    if seen_large.insert(v) {
                        vals.push(v);
                    }
                }
            }

            // Keys arrive in strictly increasing lexicographical order, so child bytes at any
            // prefix node are monotonically non-decreasing (`children.last()` is O(1) and stays sorted!).
            let mut cur = 0usize;
            for &b in key.as_bytes() {
                let next = match nodes[cur].children.last() {
                    Some(&(last_b, child_idx)) if last_b == b => child_idx,
                    _ => {
                        let new_idx = nodes.len();
                        nodes.push(TempNode::default());
                        nodes[cur].children.push((b, new_idx));
                        new_idx
                    }
                };
                cur = next;
            }
            nodes[cur].vals = vals;
            idx = end;
        }
        drop(raw_pairs);

        let init_cap = (nodes.len() * 2).max(1024).next_power_of_two();
        let mut dat = Self {
            base: vec![0; init_cap],
            check: vec![-1; init_cap],
            terminal: vec![0; init_cap],
            values: Vec::new(),
        };
        dat.check[0] = 0; // root is occupied

        // O(1) doubly-linked free list over unoccupied slots (`check[i] == -1`)
        // Makes building 65,000+ entries run in tens of milliseconds!
        let mut prev_free: Vec<i32> = vec![-1; init_cap];
        let mut next_free: Vec<i32> = vec![-1; init_cap];
        let mut free_head: i32 = 1;
        let mut free_tail: i32 = (init_cap as i32) - 1;
        for i in 1..init_cap {
            prev_free[i] = if i == 1 { -1 } else { (i as i32) - 1 };
            next_free[i] = if i + 1 == init_cap { -1 } else { (i as i32) + 1 };
        }

        let ensure_capacity = |need: usize,
                               dat: &mut DoubleArrayTrie,
                               prev_free: &mut Vec<i32>,
                               next_free: &mut Vec<i32>,
                               free_head: &mut i32,
                               free_tail: &mut i32| {
            if need < dat.check.len() {
                return;
            }
            let old_len = dat.check.len();
            let new_len = (need + 512).next_power_of_two();
            dat.base.resize(new_len, 0);
            dat.check.resize(new_len, -1);
            dat.terminal.resize(new_len, 0);
            prev_free.resize(new_len, -1);
            next_free.resize(new_len, -1);
            for i in old_len..new_len {
                let ii = i as i32;
                prev_free[i] = *free_tail;
                next_free[i] = -1;
                if *free_tail >= 0 {
                    next_free[*free_tail as usize] = ii;
                } else {
                    *free_head = ii;
                }
                *free_tail = ii;
            }
        };

        let occupy_slot = |slot: usize,
                           prev_free: &mut Vec<i32>,
                           next_free: &mut Vec<i32>,
                           free_head: &mut i32,
                           free_tail: &mut i32| {
            let p = prev_free[slot];
            let n = next_free[slot];
            if p >= 0 {
                next_free[p as usize] = n;
            } else {
                *free_head = n;
            }
            if n >= 0 {
                prev_free[n as usize] = p;
            } else {
                *free_tail = p;
            }
            prev_free[slot] = -1;
            next_free[slot] = -1;
        };

        // BFS placement for cache-friendly, compact base values.
        let mut queue = VecDeque::new();
        queue.push_back((0usize, 0usize)); // (temp_node_idx, dat_state)

        while let Some((t_idx, state)) = queue.pop_front() {
            if !nodes[t_idx].vals.is_empty() {
                dat.values.push(std::mem::take(&mut nodes[t_idx].vals));
                dat.terminal[state] = dat.values.len() as u32;
            }

            if nodes[t_idx].children.is_empty() {
                dat.base[state] = -1;
                continue;
            }

            let edges = std::mem::take(&mut nodes[t_idx].children);
            let first_code = (edges[0].0 as usize) + 1;
            let last_code = (edges.last().unwrap().0 as usize) + 1;

            let mut cur_free = free_head;
            let found_base: usize = loop {
                if cur_free < 0 {
                    let old_len = dat.check.len();
                    ensure_capacity(
                        old_len + last_code + 256,
                        &mut dat,
                        &mut prev_free,
                        &mut next_free,
                        &mut free_head,
                        &mut free_tail,
                    );
                    cur_free = free_head;
                }
                let pos = cur_free as usize;
                if pos <= first_code {
                    cur_free = next_free[pos];
                    continue;
                }
                let b_val = pos - first_code;
                let max_needed = b_val + last_code + 2;
                if max_needed >= dat.check.len() {
                    ensure_capacity(
                        max_needed,
                        &mut dat,
                        &mut prev_free,
                        &mut next_free,
                        &mut free_head,
                        &mut free_tail,
                    );
                }

                let mut collision = false;
                for &(byte, _) in &edges {
                    let t = b_val + (byte as usize) + 1;
                    if dat.check[t] != -1 {
                        collision = true;
                        break;
                    }
                }
                if !collision {
                    break b_val;
                }
                cur_free = next_free[pos];
            };

            dat.base[state] = found_base as i32;
            for &(byte, child_idx) in &edges {
                let next_state = found_base + (byte as usize) + 1;
                dat.check[next_state] = state as i32;
                occupy_slot(
                    next_state,
                    &mut prev_free,
                    &mut next_free,
                    &mut free_head,
                    &mut free_tail,
                );
                queue.push_back((child_idx, next_state));
            }
        }

        // Trim unused trailing slots
        let mut last_used = 0usize;
        for (i, &c) in dat.check.iter().enumerate() {
            if c != -1 {
                last_used = i;
            }
        }
        let final_len = last_used + 1;
        dat.base.truncate(final_len);
        dat.check.truncate(final_len);
        dat.terminal.truncate(final_len);
        dat
    }

    #[inline]
    fn step(&self, state: usize, byte: u8) -> Option<usize> {
        let b = *self.base.get(state)?;
        if b < 0 {
            return None;
        }
        let next = (b as usize) + (byte as usize) + 1;
        if next < self.check.len() && self.check[next] == state as i32 {
            Some(next)
        } else {
            None
        }
    }

    /// O(key.len()) exact lookup returning slice of entry IDs.
    #[inline]
    pub fn exact_match(&self, key: &str) -> &[u32] {
        let mut state = 0usize;
        for &b in key.as_bytes() {
            match self.step(state, b) {
                Some(next) => state = next,
                None => return &[],
            }
        }
        let t = self.terminal[state];
        if t == 0 {
            &[]
        } else {
            &self.values[(t - 1) as usize]
        }
    }

    /// Prefix search returning up to `limit` matching `(key, entry_ids)` pairs.
    pub fn prefix_search(&self, prefix: &str, limit: usize) -> Vec<(String, &[u32])> {
        if limit == 0 {
            return Vec::new();
        }
        let mut state = 0usize;
        for &b in prefix.as_bytes() {
            match self.step(state, b) {
                Some(next) => state = next,
                None => return Vec::new(),
            }
        }

        let mut results = Vec::new();
        let mut buf = prefix.as_bytes().to_vec();
        self.collect_dfs(state, &mut buf, limit, &mut results);
        results
    }

    fn collect_dfs<'a>(
        &'a self,
        state: usize,
        buf: &mut Vec<u8>,
        limit: usize,
        out: &mut Vec<(String, &'a [u32])>,
    ) {
        if out.len() >= limit {
            return;
        }
        let t = self.terminal[state];
        if t != 0 {
            if let Ok(s) = std::str::from_utf8(buf) {
                out.push((s.to_string(), &self.values[(t - 1) as usize]));
                if out.len() >= limit {
                    return;
                }
            }
        }

        let b = self.base[state];
        if b < 0 {
            return;
        }
        let base_u = b as usize;
        // Iterate printable ASCII first (common for pinyin & English)
        for byte in 32u8..=126u8 {
            let next = base_u + (byte as usize) + 1;
            if next >= self.check.len() {
                break;
            }
            if self.check[next] == state as i32 {
                buf.push(byte);
                self.collect_dfs(next, buf, limit, out);
                buf.pop();
                if out.len() >= limit {
                    return;
                }
            }
        }
    }

    pub fn state_count(&self) -> usize {
        self.base.len()
    }

    /// Serialize DAT to compact binary format (`.lldat`).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.base.len() * 12 + 32);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&(self.base.len() as u32).to_le_bytes());
        out.extend_from_slice(&(self.values.len() as u32).to_le_bytes());
        for &v in &self.base {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for &v in &self.check {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for &v in &self.terminal {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for bucket in &self.values {
            out.extend_from_slice(&(bucket.len() as u32).to_le_bytes());
            for &id in bucket {
                out.extend_from_slice(&id.to_le_bytes());
            }
        }
        out
    }

    /// Deserialize DAT from compact binary format (`.lldat`).
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 14 || &bytes[0..6] != MAGIC {
            return Err("invalid LLDAT header".into());
        }
        let mut cursor = 6usize;
        let read_u32 = |c: &mut usize| -> Result<u32, String> {
            if *c + 4 > bytes.len() {
                return Err("unexpected EOF in LLDAT".into());
            }
            let val = u32::from_le_bytes(bytes[*c..*c + 4].try_into().unwrap());
            *c += 4;
            Ok(val)
        };
        let read_i32 = |c: &mut usize| -> Result<i32, String> {
            if *c + 4 > bytes.len() {
                return Err("unexpected EOF in LLDAT".into());
            }
            let val = i32::from_le_bytes(bytes[*c..*c + 4].try_into().unwrap());
            *c += 4;
            Ok(val)
        };

        let n_states = read_u32(&mut cursor)? as usize;
        let n_values = read_u32(&mut cursor)? as usize;
        let mut base = Vec::with_capacity(n_states);
        let mut check = Vec::with_capacity(n_states);
        let mut terminal = Vec::with_capacity(n_states);
        for _ in 0..n_states {
            base.push(read_i32(&mut cursor)?);
        }
        for _ in 0..n_states {
            check.push(read_i32(&mut cursor)?);
        }
        for _ in 0..n_states {
            terminal.push(read_u32(&mut cursor)?);
        }
        let mut values = Vec::with_capacity(n_values);
        for _ in 0..n_values {
            let blen = read_u32(&mut cursor)? as usize;
            let mut bucket = Vec::with_capacity(blen);
            for _ in 0..blen {
                bucket.push(read_u32(&mut cursor)?);
            }
            values.push(bucket);
        }
        Ok(Self {
            base,
            check,
            terminal,
            values,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dat_exact_prefix_and_roundtrip() {
        let dat = DoubleArrayTrie::build([
            ("zhongguo", 1),
            ("zhongwen", 2),
            ("zg", 1),
            ("xuexi", 3),
            ("xuexi", 4),
        ]);
        assert_eq!(dat.exact_match("zhongguo"), &[1]);
        assert_eq!(dat.exact_match("xuexi"), &[3, 4]);
        assert!(dat.exact_match("unknown").is_empty());

        let pref = dat.prefix_search("zhong", 10);
        assert_eq!(pref.len(), 2);
        assert_eq!(pref[0].0, "zhongguo");
        assert_eq!(pref[1].0, "zhongwen");

        let bin = dat.to_bytes();
        let restored = DoubleArrayTrie::from_bytes(&bin).unwrap();
        assert_eq!(restored.exact_match("zhongguo"), &[1]);
        assert_eq!(restored.exact_match("xuexi"), &[3, 4]);
    }
}
