//! An interpolation whose X difference overflows must not empty the kernel of
//! a direct deconvolution (#585).

use stokesforge_analysis::deconv::{deconvolve, DirectMethod};
use stokesforge_analysis::series::Series;
use stokesforge_analysis::AnalysisError;

#[test]
fn an_irf_spanning_the_whole_f64_range_still_gives_a_kernel() {
    let signal = Series::new(vec![-0.5e308, 0.0, 0.5e308], vec![0.0, 1.0, 0.0]);
    let irf = Series::new(vec![-1e308, 1e308], vec![0.0, 2.0]);
    match deconvolve(
        &signal,
        &irf,
        0.0,
        DirectMethod::Wiener { noise: Some(0.01) },
    ) {
        Ok(r) => assert!(r.values.iter().all(|v| v.is_finite()), "{:?}", r.values),
        Err(AnalysisError::EmptyResponse) => panic!("the kernel is empty"),
        Err(e) => panic!("unexpected refusal: {e:?}"),
    }
}
