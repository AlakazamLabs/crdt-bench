//! One adapter per library. Each is short on purpose: it should be easy to check that a
//! library is used the way its own documentation recommends.

pub mod automerge;
pub mod diamond_types;
pub mod kessel;
pub mod loro;
pub mod yrs;

use crate::TextCrdt;

/// Every library, in table order.
#[cfg(feature = "kessel-multi")]
pub const LIBRARIES: &[&str] = &["kessel-crdt", "kessel-crdt-provisional", "yrs", "automerge", "loro", "diamond-types"];
/// Every library, in table order: without feature `kessel-multi`, no low-level kessel row.
#[cfg(not(feature = "kessel-multi"))]
pub const LIBRARIES: &[&str] = &["kessel-crdt-provisional", "yrs", "automerge", "loro", "diamond-types"];

/// Something to do with one library's adapter type.
pub trait ForLibrary {
    /// What it returns.
    type Out;
    /// Do it with adapter `T`.
    fn with<T: TextCrdt>(self) -> Self::Out;
}

/// Run `f` with the adapter of library `name`; `None` for an unknown name.
pub fn with_library<F: ForLibrary>(name: &str, f: F) -> Option<F::Out> {
    Some(match name {
        #[cfg(feature = "kessel-multi")]
        "kessel-crdt" => f.with::<kessel::KesselText>(),
        "kessel-crdt-provisional" => f.with::<kessel::KesselText<kessel::Provisional>>(),
        "yrs" => f.with::<yrs::YrsText>(),
        "automerge" => f.with::<automerge::AutomergeText>(),
        "loro" => f.with::<loro::LoroTextDoc>(),
        "diamond-types" => f.with::<diamond_types::DiamondText>(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use crate::{reftext::convert, replay, workload, TextCrdt};

    /// The premise: a library replaying a workload ends with exactly the reference text, and a
    /// save loads back to the same text.
    fn ends_equal<T: TextCrdt>() {
        for name in workload::NAMES {
            let ops = workload::generate(name, 2000).expect("a known workload");
            let (unit_ops, expected) = convert(&ops, T::UNIT);
            let mut doc: T = replay(&unit_ops);
            assert_eq!(doc.text(), expected, "{} on {name}: text differs from the reference", T::NAME);
            let saved = doc.save();
            assert_eq!(T::load(&saved).text(), expected, "{} on {name}: text differs after save and load", T::NAME);
        }
    }

    #[cfg(feature = "kessel-multi")]
    #[test]
    fn kessel_ends_equal() {
        ends_equal::<super::kessel::KesselText>();
    }

    /// The provisional row cuts its store many times over a workload (2,000 edits: 20 cuts) and
    /// still ends with the reference text, from its own store too.
    #[test]
    fn kessel_provisional_ends_equal() {
        ends_equal::<super::kessel::KesselText<super::kessel::Provisional>>();
    }

    /// The several-author premise, for every library: convergence, the same characters, each
    /// author's order kept.
    fn converges<T: TextCrdt>() {
        for name in workload::CONCURRENT {
            if let Err(why) = crate::run::concurrent::<T>(name, 900) {
                panic!("{why}");
            }
        }
    }

    /// The exchanging premise, for every library: every round's texts match the reference,
    /// every document converges at every exchange, and the final text holds exactly the
    /// characters typed and not deleted.
    fn exchanges<T: TextCrdt>() {
        for name in workload::EXCHANGING {
            match crate::run::exchanging::<T>(name, 900) {
                Ok(rows) => assert!(
                    rows.iter().any(|(m, v)| *m == "exchanges" && *v >= 4),
                    "{} on {name}: too few exchanges",
                    T::NAME
                ),
                Err(why) => panic!("{why}"),
            }
        }
    }

    #[test]
    fn every_library_converges_while_exchanging() {
        #[cfg(feature = "kessel-multi")]
        exchanges::<super::kessel::KesselText>();
        exchanges::<super::yrs::YrsText>();
        exchanges::<super::automerge::AutomergeText>();
        exchanges::<super::loro::LoroTextDoc>();
        exchanges::<super::diamond_types::DiamondText>();
    }

    #[test]
    fn every_library_converges() {
        #[cfg(feature = "kessel-multi")]
        converges::<super::kessel::KesselText>();
        converges::<super::yrs::YrsText>();
        converges::<super::automerge::AutomergeText>();
        converges::<super::loro::LoroTextDoc>();
        converges::<super::diamond_types::DiamondText>();
    }

    /// The premise check must be able to fail: a library that counts bytes, fed positions in
    /// scalars on a multilingual workload, must end with different text or refuse an edit.
    #[test]
    fn a_wrong_unit_fails_the_premise() {
        let ops = workload::generate("random-edits-multilingual", 2000).expect("a known workload");
        let (wrong_ops, expected) = convert(&ops, crate::Unit::Scalars);
        assert_eq!(super::yrs::YrsText::UNIT, crate::Unit::Bytes);
        let outcome = std::panic::catch_unwind(|| replay::<super::yrs::YrsText>(&wrong_ops).text());
        assert!(
            !outcome.is_ok_and(|text| text == expected),
            "positions in the wrong unit still gave the reference text"
        );
    }

    #[test]
    fn yrs_ends_equal() {
        ends_equal::<super::yrs::YrsText>();
    }

    #[test]
    fn automerge_ends_equal() {
        ends_equal::<super::automerge::AutomergeText>();
    }

    #[test]
    fn loro_ends_equal() {
        ends_equal::<super::loro::LoroTextDoc>();
    }

    #[test]
    fn diamond_types_ends_equal() {
        ends_equal::<super::diamond_types::DiamondText>();
    }
}
