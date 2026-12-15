use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::ops::{Deref, DerefMut, Index, IndexMut, RangeBounds};
use std::slice::SliceIndex;
use std::sync::Arc;

/// Copy-on-write vector backed by `Arc<Vec<T>>`.
///
/// Cloning a `SharedVec` is O(1) (atomic reference-count increment). Mutating
/// through `make_mut` or any mutating method triggers `Arc::make_mut`, cloning
/// the underlying `Vec<T>` only when it is shared with another snapshot (such
/// as an Undo/Redo history entry).
///
/// Serializes and deserializes identically to `Vec<T>` across all project
/// formats (JSON, YAML, TOML, APS).
pub struct SharedVec<T>(Arc<Vec<T>>);

impl<T> SharedVec<T> {
    pub fn new() -> Self {
        Self(Arc::new(Vec::new()))
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self(Arc::new(Vec::with_capacity(capacity)))
    }

    pub fn from_vec(vec: Vec<T>) -> Self {
        Self(Arc::new(vec))
    }

    pub fn as_slice(&self) -> &[T] {
        self.0.as_slice()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Returns `true` if `self` and `other` share the exact same underlying
    /// `Arc<Vec<T>>` allocation (O(1) pointer equality).
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Returns the number of strong `Arc` references to the underlying buffer.
    pub fn strong_count(&self) -> usize {
        Arc::strong_count(&self.0)
    }
}

impl<T: Clone> SharedVec<T> {
    /// Returns a mutable reference to the underlying `Vec<T>`, cloning it only
    /// if the allocation is currently shared (`Arc::make_mut`).
    pub fn make_mut(&mut self) -> &mut Vec<T> {
        Arc::make_mut(&mut self.0)
    }

    pub fn into_vec(self) -> Vec<T> {
        Arc::unwrap_or_clone(self.0)
    }

    pub fn as_mut_slice(&mut self) -> &mut [T] {
        self.make_mut().as_mut_slice()
    }

    pub fn push(&mut self, value: T) {
        self.make_mut().push(value);
    }

    pub fn pop(&mut self) -> Option<T> {
        self.make_mut().pop()
    }

    pub fn insert(&mut self, index: usize, element: T) {
        self.make_mut().insert(index, element);
    }

    pub fn remove(&mut self, index: usize) -> T {
        self.make_mut().remove(index)
    }

    pub fn swap_remove(&mut self, index: usize) -> T {
        self.make_mut().swap_remove(index)
    }

    pub fn retain<F>(&mut self, f: F)
    where
        F: FnMut(&T) -> bool,
    {
        self.make_mut().retain(f);
    }

    pub fn retain_mut<F>(&mut self, f: F)
    where
        F: FnMut(&mut T) -> bool,
    {
        self.make_mut().retain_mut(f);
    }

    pub fn clear(&mut self) {
        if !self.0.is_empty() {
            if Arc::strong_count(&self.0) > 1 {
                self.0 = Arc::new(Vec::new());
            } else {
                self.make_mut().clear();
            }
        }
    }

    pub fn truncate(&mut self, len: usize) {
        if len < self.0.len() {
            self.make_mut().truncate(len);
        }
    }

    pub fn resize(&mut self, new_len: usize, value: T) {
        self.make_mut().resize(new_len, value);
    }

    pub fn resize_with<F>(&mut self, new_len: usize, f: F)
    where
        F: FnMut() -> T,
    {
        self.make_mut().resize_with(new_len, f);
    }

    pub fn append(&mut self, other: &mut Vec<T>) {
        self.make_mut().append(other);
    }

    pub fn extend_from_slice(&mut self, other: &[T]) {
        self.make_mut().extend_from_slice(other);
    }

    pub fn drain<R>(&mut self, range: R) -> std::vec::Drain<'_, T>
    where
        R: RangeBounds<usize>,
    {
        self.make_mut().drain(range)
    }

    pub fn split_off(&mut self, at: usize) -> Vec<T> {
        self.make_mut().split_off(at)
    }

    pub fn dedup_by<F>(&mut self, same_bucket: F)
    where
        F: FnMut(&mut T, &mut T) -> bool,
    {
        self.make_mut().dedup_by(same_bucket);
    }
}

impl<T> Clone for SharedVec<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> Default for SharedVec<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: fmt::Debug> fmt::Debug for SharedVec<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.as_slice().fmt(f)
    }
}

impl<T: PartialEq> PartialEq for SharedVec<T> {
    fn eq(&self, other: &Self) -> bool {
        if Arc::ptr_eq(&self.0, &other.0) {
            return true;
        }
        self.0.as_slice() == other.0.as_slice()
    }
}

impl<T: Eq> Eq for SharedVec<T> {}

impl<T: PartialEq> PartialEq<Vec<T>> for SharedVec<T> {
    fn eq(&self, other: &Vec<T>) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl<T: PartialEq> PartialEq<[T]> for SharedVec<T> {
    fn eq(&self, other: &[T]) -> bool {
        self.0.as_slice() == other
    }
}

impl<T: PartialEq> PartialEq<&[T]> for SharedVec<T> {
    fn eq(&self, other: &&[T]) -> bool {
        self.0.as_slice() == *other
    }
}

impl<T: PartialEq, const N: usize> PartialEq<[T; N]> for SharedVec<T> {
    fn eq(&self, other: &[T; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl<T> Deref for SharedVec<T> {
    type Target = [T];

    fn deref(&self) -> &Self::Target {
        self.0.as_slice()
    }
}

impl<T: Clone> DerefMut for SharedVec<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.make_mut().as_mut_slice()
    }
}

impl<T> AsRef<[T]> for SharedVec<T> {
    fn as_ref(&self) -> &[T] {
        self.0.as_slice()
    }
}

impl<T, I: SliceIndex<[T]>> Index<I> for SharedVec<T> {
    type Output = I::Output;

    fn index(&self, index: I) -> &Self::Output {
        &self.0.as_slice()[index]
    }
}

impl<T: Clone, I: SliceIndex<[T]>> IndexMut<I> for SharedVec<T> {
    fn index_mut(&mut self, index: I) -> &mut Self::Output {
        &mut self.make_mut().as_mut_slice()[index]
    }
}

impl<T> From<Vec<T>> for SharedVec<T> {
    fn from(vec: Vec<T>) -> Self {
        Self::from_vec(vec)
    }
}

impl<T: Clone> From<&[T]> for SharedVec<T> {
    fn from(slice: &[T]) -> Self {
        Self::from_vec(slice.to_vec())
    }
}

impl<T, const N: usize> From<[T; N]> for SharedVec<T> {
    fn from(array: [T; N]) -> Self {
        Self::from_vec(array.into())
    }
}

impl<T> FromIterator<T> for SharedVec<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        Self::from_vec(iter.into_iter().collect())
    }
}

impl<T: Clone> Extend<T> for SharedVec<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        self.make_mut().extend(iter);
    }
}

impl<'a, T> IntoIterator for &'a SharedVec<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.as_slice().iter()
    }
}

impl<'a, T: Clone> IntoIterator for &'a mut SharedVec<T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.make_mut().as_mut_slice().iter_mut()
    }
}

impl<T: Clone> IntoIterator for SharedVec<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        self.into_vec().into_iter()
    }
}

impl<T: Serialize> Serialize for SharedVec<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.as_slice().serialize(serializer)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for SharedVec<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::<T>::deserialize(deserializer).map(Self::from_vec)
    }
}

#[cfg(test)]
mod tests {
    use super::SharedVec;

    #[test]
    fn clone_shares_allocation_and_make_mut_forks_on_write() {
        let a = SharedVec::from(vec![1, 2, 3]);
        let mut b = a.clone();
        assert!(a.ptr_eq(&b));
        assert_eq!(a.strong_count(), 2);

        b.push(4);
        assert!(!a.ptr_eq(&b));
        assert_eq!(a.strong_count(), 1);
        assert_eq!(b.strong_count(), 1);
        assert_eq!(a, [1, 2, 3]);
        assert_eq!(b, [1, 2, 3, 4]);
    }

    #[test]
    fn clear_on_shared_vec_replaces_arc_without_cloning_old_elements() {
        let a = SharedVec::from(vec![10, 20, 30]);
        let mut b = a.clone();
        b.clear();
        assert!(b.is_empty());
        assert_eq!(a, [10, 20, 30]);
        assert_eq!(a.strong_count(), 1);
    }

    #[test]
    fn serde_round_trip_matches_plain_vec_json() {
        let shared = SharedVec::from(vec!["ka".to_string(), "ma".to_string()]);
        let plain = vec!["ka".to_string(), "ma".to_string()];

        let shared_json = serde_json::to_string(&shared).expect("serialize SharedVec");
        let plain_json = serde_json::to_string(&plain).expect("serialize Vec");
        assert_eq!(shared_json, plain_json);

        let decoded: SharedVec<String> =
            serde_json::from_str(&plain_json).expect("deserialize SharedVec");
        assert_eq!(decoded, shared);
    }
}
