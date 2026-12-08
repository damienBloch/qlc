//! Sets of places.

use crate::resolved_ast::LocatedPlaceId;

/// A set of places of one function, given by their [`LocatedPlaceId`].
///
/// It follows these rules:
///
/// 1. it has at least one place;
/// 2. it has no place twice.
///
/// The places have no order: two sets with the same places are equal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceSet {
    /// The places, in strictly increasing order of their ids.
    places: Vec<LocatedPlaceId>,
}

impl PlaceSet {
    /// Creates the set of the places `places`, given in any order.
    /// Returns an error if `places` does not follow the rules of [`PlaceSet`].
    pub fn new(places: impl IntoIterator<Item = LocatedPlaceId>) -> Result<Self, PlaceSetError> {
        let mut places: Vec<LocatedPlaceId> = places.into_iter().collect();
        places.sort_by_key(|place| place.0);
        if places.is_empty() {
            return Err(PlaceSetError::Empty);
        }
        if let Some(pair) = places.windows(2).find(|pair| pair[0] == pair[1]) {
            return Err(PlaceSetError::Duplicate(pair[0]));
        }
        Ok(PlaceSet { places })
    }

    /// Whether `place` is in the set.
    pub fn contains(&self, place: LocatedPlaceId) -> bool {
        self.places.contains(&place)
    }

    /// Whether every place of the set is in `other`.
    pub fn is_subset(&self, other: &PlaceSet) -> bool {
        self.iter().all(|place| other.contains(place))
    }

    /// The number of places of the set.
    // A place set is never empty, so `is_empty` would always return `false`.
    #[allow(clippy::len_without_is_empty)]
    pub fn len(&self) -> usize {
        self.places.len()
    }

    /// The place of the set, if the set has exactly one place.
    pub fn single(&self) -> Option<LocatedPlaceId> {
        match self.places[..] {
            [place] => Some(place),
            [] => unreachable!("A place set should never be empty"),
            _ => None,
        }
    }

    /// The places of the set, in increasing order of their ids.
    pub fn iter(&self) -> impl Iterator<Item = LocatedPlaceId> + '_ {
        self.places.iter().copied()
    }
}

/// The reason why some places are not a [`PlaceSet`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceSetError {
    /// There is no place.
    Empty,
    /// This place is listed more than once.
    /// If several places are listed more than once, it is the one with the smallest id.
    Duplicate(LocatedPlaceId),
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The result of creating the set of the places whose ids are `ids`.
    fn try_set(ids: &[usize]) -> Result<PlaceSet, PlaceSetError> {
        PlaceSet::new(ids.iter().map(|&id| LocatedPlaceId(id)))
    }

    /// The set of the places whose ids are `ids`.
    fn set(ids: &[usize]) -> PlaceSet {
        try_set(ids).expect("the ids should be a valid place set")
    }

    #[test]
    fn iter_gives_the_places_in_increasing_order_of_their_ids() {
        let ids: Vec<usize> = set(&[2, 0, 1]).iter().map(|place| place.0).collect();
        assert_eq!(ids, [0, 1, 2]);
    }

    #[test]
    fn sets_with_the_same_places_in_another_order_are_equal() {
        assert_eq!(set(&[1, 0]), set(&[0, 1]));
    }

    #[test]
    fn place_set_without_places_is_an_error() {
        assert_eq!(try_set(&[]), Err(PlaceSetError::Empty));
    }

    #[test]
    fn place_set_with_a_place_twice_is_an_error() {
        assert_eq!(
            try_set(&[2, 1, 0, 2, 1]),
            Err(PlaceSetError::Duplicate(LocatedPlaceId(1)))
        );
    }

    #[test]
    fn contains_tells_whether_a_place_is_in_the_set() {
        let places = set(&[0, 2]);
        assert!(places.contains(LocatedPlaceId(0)));
        assert!(places.contains(LocatedPlaceId(2)));
        assert!(!places.contains(LocatedPlaceId(1)));
    }

    #[test]
    fn len_is_the_number_of_places() {
        assert_eq!(set(&[0, 2]).len(), 2);
    }

    #[test]
    fn single_is_the_place_of_a_set_with_one_place() {
        assert_eq!(set(&[1]).single(), Some(LocatedPlaceId(1)));
        assert_eq!(set(&[0, 1]).single(), None);
    }

    #[test]
    fn is_subset_tells_whether_every_place_is_in_the_other_set() {
        assert!(set(&[1]).is_subset(&set(&[0, 1])));
        assert!(set(&[0, 1]).is_subset(&set(&[0, 1])));
        assert!(!set(&[0, 2]).is_subset(&set(&[0, 1])));
    }
}
