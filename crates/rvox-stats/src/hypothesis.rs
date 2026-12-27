//! Rank-based tests: Kruskal-Wallis, Mann-Whitney U, all pairs with the Holm adjustment.

use crate::special::{chi_square_sf, normal_sf};
use crate::summary::{Group, check_finite};
use crate::text::number;
use rvox_core::{Error, Result};

/// Largest `n1 * n2` for which the exact distribution of U is counted.
const EXACT_LIMIT: usize = 400;
/// Largest number of arrangements that the exact permutation test counts one by one.
const EXACT_ARRANGEMENTS: f64 = 2.0e6;

/// The number of ways to deal all specimens into groups of the given sizes:
/// `N! / (n1! * n2! * ...)`, with `N` the number of all specimens.
///
/// In words: line the specimens up by rank and hand out group names; this is the number of
/// different hand-outs. Example: 3 and 3 specimens: 6! / (3! * 3!) = 20. Three groups of 4:
/// 12! / (4! * 4! * 4!) = 34 650.
fn arrangements(sizes: &[usize]) -> f64 {
    let mut ways = 1.0f64;
    let mut placed = 0usize;
    for &n in sizes {
        for k in 1..=n {
            placed += 1;
            ways *= placed as f64 / k as f64;
        }
    }
    ways
}

/// Exact p-value of a rank test by counting every arrangement (a permutation test).
///
/// `ranks` are the ranks of all specimens (equal values share a rank), the first
/// `sizes[0]` belong to group 1, the next `sizes[1]` to group 2, and so on.
///
/// The idea: if the groups did not differ, the group names would be no more than labels
/// dealt out at random, and every way of dealing them would be equally likely. For each
/// way the function computes how far apart the groups are,
/// `S = R1^2 / n1 + R2^2 / n2 + ...` (`R` = sum of the ranks of a group, `n` = its size;
/// S is large when some groups hold mostly high and others mostly low ranks; H of the
/// Kruskal-Wallis test and U of the Mann-Whitney test rise and fall with S). Then
/// `p = (ways with S at least as large as observed) / (all ways)`.
/// Example: 1, 1, 1 against 2, 2, 2: of the 20 ways only 2 separate the groups fully, so
/// p = 2 / 20 = 0.1.
///
/// This needs no approximation and is right with equal values and with small groups. The
/// caller checks with [`arrangements`] that the number of ways is small enough to count.
fn exact_rank_p(ranks: &[f64], sizes: &[usize]) -> f64 {
    let spread = |sums: &[f64]| sums.iter().zip(sizes).map(|(s, &n)| s * s / n as f64).sum::<f64>();
    let mut observed = vec![0.0; sizes.len()];
    let mut first = 0;
    for (g, &n) in sizes.iter().enumerate() {
        observed[g] = ranks[first..first + n].iter().sum();
        first += n;
    }
    let target = spread(&observed);
    // Rounding: two ways with the same S must count as equal.
    let limit = target - 1e-9 * target.abs().max(1.0);

    struct Count<'a> {
        ranks: &'a [f64],
        sizes: &'a [usize],
        limit: f64,
        hits: f64,
        all: f64,
    }
    // Give specimen `i` to each group that still has room, then go on with specimen i + 1.
    fn deal(c: &mut Count, i: usize, left: &mut [usize], sums: &mut [f64]) {
        if i == c.ranks.len() {
            let s: f64 = sums.iter().zip(c.sizes).map(|(s, &n)| s * s / n as f64).sum();
            c.all += 1.0;
            if s >= c.limit {
                c.hits += 1.0;
            }
            return;
        }
        for g in 0..left.len() {
            if left[g] > 0 {
                left[g] -= 1;
                sums[g] += c.ranks[i];
                deal(c, i + 1, left, sums);
                sums[g] -= c.ranks[i];
                left[g] += 1;
            }
        }
    }
    let mut count = Count { ranks, sizes, limit, hits: 0.0, all: 0.0 };
    deal(&mut count, 0, &mut sizes.to_vec(), &mut vec![0.0; sizes.len()]);
    if count.all > 0.0 { (count.hits / count.all).min(1.0) } else { 1.0 }
}

/// The answer of one test.
#[derive(Clone, Debug, PartialEq)]
pub struct TestResult {
    /// "Kruskal-Wallis" or "Mann-Whitney U".
    pub test: &'static str,
    /// H, or U of the first group.
    pub statistic: f64,
    /// Degrees of freedom (Kruskal-Wallis only).
    pub df: Option<u32>,
    /// The p-value, 0 to 1.
    pub p: f64,
    /// True when `p` comes from the exact distribution.
    pub exact: bool,
    /// Kruskal-Wallis: epsilon squared. Mann-Whitney: rank-biserial correlation.
    pub effect: Option<f64>,
    /// Limits of this result in plain language.
    pub notes: Vec<String>,
}

/// One pair of groups compared with Mann-Whitney.
#[derive(Clone, Debug, PartialEq)]
pub struct PairResult {
    pub a: String,
    pub b: String,
    /// U of group `a`.
    pub u: f64,
    /// p-value of this pair alone.
    pub p: f64,
    /// p-value adjusted for the number of pairs (Holm).
    pub p_holm: f64,
    pub exact: bool,
}

/// Ranks 1..=n of the pooled values, in the order of `values`, and the sizes of the groups
/// of equal values.
///
/// What a rank is: sort all values; the smallest gets rank 1, the next rank 2, and so on.
/// Equal values ("ties") cannot be ordered, so each of them gets the mean of the ranks they
/// occupy together. Example: 7, 3, 7, 9 sorted is 3, 7, 7, 9; the two 7s occupy ranks 2 and
/// 3 and both get 2.5, so the answer is `[2.5, 1, 2.5, 4]`.
/// Why ranks: a rank test only looks at the order of the specimens, so one very large value
/// cannot dominate and no bell-shaped distribution has to be assumed.
///
/// The second list holds the size of every group of 2 or more equal values (here `[2]`), in
/// ascending order of the value. It is empty when all values differ. Callers must pass
/// finite values; a NaN never ties with anything.
pub fn rank_with_ties(values: &[f64]) -> (Vec<f64>, Vec<usize>) {
    let mut order: Vec<usize> = (0..values.len()).collect();
    order.sort_by(|&i, &j| values[i].total_cmp(&values[j]));
    let mut ranks = vec![0.0; values.len()];
    let mut ties = Vec::new();
    let mut start = 0;
    while start < order.len() {
        let mut end = start + 1;
        while end < order.len() && values[order[end]] == values[order[start]] {
            end += 1;
        }
        // Positions start..end (counted from 0) are ranks start+1 ..= end; their mean is
        // (first rank + last rank) / 2.
        let mean_rank = (start + 1 + end) as f64 / 2.0;
        for &i in &order[start..end] {
            ranks[i] = mean_rank;
        }
        if end - start > 1 {
            ties.push(end - start);
        }
        start = end;
    }
    (ranks, ties)
}

/// The tie sum `sum of (t^3 - t)` over all groups of equal values, `t` = size of a group.
/// It measures how much information the ties take away; it is 0 without ties. Example:
/// one pair gives 2^3 - 2 = 6, one triple gives 27 - 3 = 24.
fn tie_sum(ties: &[usize]) -> f64 {
    ties.iter().map(|&t| (t as f64).powi(3) - t as f64).sum()
}

/// The groups that have at least one value; an error when there are fewer than two.
fn with_data(groups: &[Group]) -> Result<Vec<&Group>> {
    check_finite(groups)?;
    let used: Vec<&Group> = groups.iter().filter(|g| !g.values.is_empty()).collect();
    if used.len() < 2 {
        return Err(Error::invalid(format!("a comparison needs at least 2 groups with values, found {}", used.len())));
    }
    Ok(used)
}

/// Notes about groups that were left out because they are empty.
fn skipped_notes(groups: &[Group]) -> Vec<String> {
    groups.iter().filter(|g| g.values.is_empty()).map(|g| format!("Group \"{}\" has no values and was left out.", g.name)).collect()
}

/// The smallest two-sided p-value the exact Mann-Whitney test can give with group sizes
/// `n1` and `n2`: `2 / C(n1 + n2, n1)`, at most 1.
///
/// In words: `C(n1 + n2, n1)` is the number of ways to choose which of the pooled specimens
/// belong to the first group. The most extreme result (one group entirely above the other)
/// is 1 of these ways, and two-sided counting doubles it. Example: 3 and 3 specimens have
/// `C(6, 3) = 20` ways, so p can never be below `2/20 = 0.1`.
fn smallest_exact_p(n1: usize, n2: usize) -> f64 {
    let small = n1.min(n2);
    let total = n1 + n2;
    let mut ways = 1.0f64;
    for k in 1..=small {
        ways *= (total - small + k) as f64 / k as f64;
    }
    (2.0 / ways).min(1.0)
}

/// The smallest Holm-adjusted p any pair can reach: the number of pairs times the smallest
/// p of a single pair (the first step of Holm multiplies the smallest p by the number of
/// tests), at most 1. `None` for fewer than two groups.
fn smallest_adjusted_p(sizes: &[usize]) -> Option<f64> {
    let mut pairs = 0usize;
    let mut best = f64::INFINITY;
    for (i, &a) in sizes.iter().enumerate() {
        for &b in &sizes[i + 1..] {
            pairs += 1;
            best = best.min(smallest_exact_p(a, b));
        }
    }
    (pairs > 0).then(|| (best * pairs as f64).min(1.0))
}

/// The number of values of each group.
fn sizes_of(groups: &[&Group]) -> Vec<usize> {
    groups.iter().map(|g| g.values.len()).collect()
}

/// The note for two groups that are too small for an exact p below 0.05, when they are.
fn two_group_limit(n1: usize, n2: usize) -> Option<String> {
    let floor = smallest_exact_p(n1, n2);
    (floor >= 0.05).then(|| {
        format!(
            "With {n1} and {n2} specimens the smallest possible exact p is {}: a result below 0.05 is impossible, whatever the data.",
            number(floor, 3)
        )
    })
}

/// The note for three groups or more whose pairs cannot reach an adjusted p below 0.05, when
/// that is so.
fn pair_limit(sizes: &[usize]) -> Option<String> {
    smallest_adjusted_p(sizes).filter(|&f| f >= 0.05).map(|floor| {
        format!(
            "With these group sizes no pair can reach an adjusted p below 0.05 with an exact test (lowest possible: {}). More specimens are needed.",
            number(floor, 3)
        )
    })
}

/// The warning for planned group sizes (specimens in each group), before there are values:
/// `Some` when the groups are so small that the comparison cannot give a p-value below 0.05.
/// Groups of size 0 are left out, as the tests leave out empty groups; with fewer than two
/// groups there is nothing to say. With two groups it is the note of [`mann_whitney`], with
/// more it is the note of [`pairwise_notes`]: the same functions make both.
pub fn group_size_warning(sizes: &[usize]) -> Option<String> {
    let used: Vec<usize> = sizes.iter().copied().filter(|&n| n > 0).collect();
    match used[..] {
        [] | [_] => None,
        [n1, n2] => two_group_limit(n1, n2),
        _ => pair_limit(&used),
    }
}

/// Notes that every test result carries.
fn common_notes(used: &[&Group], p: f64) -> Vec<String> {
    let mut notes = vec![
        "One value per specimen: the specimens must be independent (two scans of one specimen are not two specimens).".to_string(),
        "A p-value does not say how large or how important a difference is: look at the values themselves.".to_string(),
    ];
    for g in used.iter().filter(|g| g.values.len() == 1) {
        notes.push(format!("Group \"{}\" has a single specimen: the variation inside this group is unknown.", g.name));
    }
    let smallest = used.iter().map(|g| g.values.len()).min().unwrap_or(0);
    if p >= 0.05 && smallest < 10 {
        notes.push("With so few specimens, a large p-value does not show that the groups are the same.".to_string());
    }
    notes
}

/// Kruskal-Wallis H test for 2 or more groups, with the tie correction. The p-value comes
/// from the chi-square distribution with `k - 1` degrees of freedom (`k` = number of groups
/// with values). Empty groups are left out with a note.
///
/// The question it answers: if group membership had nothing to do with the values, how
/// surprising is it that the average ranks of the groups lie this far apart?
pub fn kruskal_wallis(groups: &[Group]) -> Result<TestResult> {
    let used = with_data(groups)?;
    let pooled: Vec<f64> = used.iter().flat_map(|g| g.values.iter().copied()).collect();
    let (ranks, ties) = rank_with_ties(&pooled);
    let count = pooled.len();
    let n = count as f64;
    let k = used.len();
    let all_equal = ties.first() == Some(&count);
    let sizes: Vec<usize> = used.iter().map(|g| g.values.len()).collect();
    let exact = !all_equal && arrangements(&sizes) <= EXACT_ARRANGEMENTS;

    let (h, p, effect) = if all_equal {
        // Every value is the same: all ranks are equal and H would be 0 divided by 0.
        (0.0, 1.0, None)
    } else {
        // H, the Kruskal-Wallis statistic:
        //   H = 12 / (N (N + 1)) * sum over groups of n_i * (Rbar_i - (N + 1) / 2)^2
        // N = number of all specimens, n_i = number in group i, Rbar_i = average rank in
        // group i, (N + 1) / 2 = average rank of everybody. Each group adds how far its
        // average rank is from the overall average (squared, weighted by its size); the
        // factor in front puts H on the chi-square scale. It is the same number as the
        // textbook form 12/(N(N+1)) * sum(R_i^2 / n_i) - 3(N+1), with R_i the rank sum.
        // Example: ranks 1-4, 5-8, 9-12 have averages 2.5, 6.5, 10.5 around 6.5, so
        // H = 12/(12*13) * (4*16 + 0 + 4*16) = 9.846.
        let middle = (n + 1.0) / 2.0;
        let mut first = 0;
        let mut spread = 0.0;
        for g in &used {
            let size = g.values.len();
            let mean_rank = ranks[first..first + size].iter().sum::<f64>() / size as f64;
            spread += size as f64 * (mean_rank - middle) * (mean_rank - middle);
            first += size;
        }
        let uncorrected = 12.0 / (n * (n + 1.0)) * spread;
        // Tie correction: C = 1 - sum(t^3 - t) / (N^3 - N), then H = H / C.
        // t = number of specimens that share one value, N = number of all specimens.
        // Ties make the ranks vary less than the formula above expects, which would make H
        // too small; dividing by C (a number below 1) puts it back. Without ties C = 1.
        // Example: N = 9 with three pairs gives C = 1 - 18/720 = 0.975.
        let correction = 1.0 - tie_sum(&ties) / (n * n * n - n);
        let h = uncorrected / correction;
        // p: chance of an H at least this large when the groups do not differ. Counted
        // exactly when there are few enough arrangements, else from the chi-square curve.
        let p = if exact { exact_rank_p(&ranks, &sizes) } else { chi_square_sf(h, (k - 1) as f64) };
        // Effect size epsilon squared = H / (N - 1): the share of the variation of the ranks
        // that is explained by the groups, from 0 (none) to 1 (all). Example: H = 9.85 with
        // N = 12 gives 0.895.
        (h, p, Some((h / (n - 1.0)).clamp(0.0, 1.0)))
    };

    let mut notes = skipped_notes(groups);
    if all_equal {
        notes.push("All values are equal, so there is nothing to compare: H is not defined and p is set to 1.".to_string());
    }
    let smallest = used.iter().map(|g| g.values.len()).min().unwrap_or(0);
    if exact {
        notes.push(format!(
            "Exact p-value: all {} ways of dealing the specimens into the groups were counted.",
            arrangements(&sizes).round() as u64
        ));
    } else if all_equal {
        // The note above says it all.
    } else if smallest < 5 {
        notes.push(format!("Only {smallest} specimen(s) in the smallest group: the p-value is approximate (chi-square approximation)."));
    } else {
        notes.push("The p-value uses the chi-square approximation.".to_string());
    }
    if !ties.is_empty() && !all_equal {
        notes.push("Some values are equal: they share the average rank and H is corrected for this.".to_string());
    }
    if k > 2 {
        notes.push("A small p-value says that at least one group differs from another, not which one: see the pair table.".to_string());
        if let Some(floor) = smallest_adjusted_p(&sizes).filter(|&f| f >= 0.05) {
            notes.push(format!(
                "With these group sizes no single pair of groups can reach an adjusted p below 0.05 (lowest possible: {}).",
                number(floor, 3)
            ));
        }
    }
    notes.extend(common_notes(&used, p));

    Ok(TestResult { test: "Kruskal-Wallis", statistic: h, df: Some((k - 1) as u32), p, exact, effect, notes })
}

/// How many of all arrangements of `n1` values of group A and `n2` values of group B give
/// each possible U (index 0 to `n1 * n2`).
///
/// U counts the pairs (a, b) in which the A value is larger. The counting rule
/// (recurrence): look at the largest of all values in an arrangement.
/// * If it belongs to A, it is larger than all `n2` B values, so it adds `n2` to U; the
///   remaining values are an arrangement of `n1 - 1` and `n2`.
/// * If it belongs to B, no A value beats it, so it adds nothing; the remaining values are
///   an arrangement of `n1` and `n2 - 1`.
///
/// Therefore `count(n1, n2, U) = count(n1-1, n2, U - n2) + count(n1, n2-1, U)`, starting
/// from "one arrangement with U = 0" when a group is empty. Example: 1 value in A and 2 in
/// B give U = 0, 1 or 2, one arrangement each.
fn u_distribution(n1: usize, n2: usize) -> Vec<f64> {
    // The distribution is the same with the groups swapped; loop over the smaller one.
    let (rows, columns) = (n1.min(n2), n1.max(n2));
    // previous[j] = distribution for (i - 1, j). For i = 0 it is always {U = 0: 1}.
    let mut previous: Vec<Vec<f64>> = vec![vec![1.0]; columns + 1];
    for i in 1..=rows {
        let mut current: Vec<Vec<f64>> = Vec::with_capacity(columns + 1);
        current.push(vec![1.0]); // (i, 0)
        for j in 1..=columns {
            let mut counts = vec![0.0; i * j + 1];
            // Largest value in B: (i, j - 1), U unchanged.
            for (u, &c) in current[j - 1].iter().enumerate() {
                counts[u] += c;
            }
            // Largest value in A: (i - 1, j), U grows by j.
            for (u, &c) in previous[j].iter().enumerate() {
                counts[u + j] += c;
            }
            current.push(counts);
        }
        previous = current;
    }
    previous.pop().unwrap_or_else(|| vec![1.0])
}

/// Exact two-sided p-value of a U without ties:
/// `p = 2 * (arrangements with U <= min(U, n1*n2 - U)) / (all arrangements)`, at most 1.
///
/// In words: if the groups did not differ, every way of giving the ranks to the two groups
/// would be equally likely. p is the share of these ways that are at least as lopsided as
/// the observed one, in either direction (the distribution is symmetric, hence the 2).
fn exact_p(u: f64, n1: usize, n2: usize) -> f64 {
    let counts = u_distribution(n1, n2);
    let tail = u.min((n1 * n2) as f64 - u).round().max(0.0) as usize;
    let all: f64 = counts.iter().sum();
    let below: f64 = counts.iter().take(tail + 1).sum();
    (2.0 * below / all).min(1.0)
}

/// Mann-Whitney U test, two-sided.
///
/// The p-value is exact (all arrangements counted) when there are no ties and
/// `n1 * n2 <= 400`; otherwise the normal approximation with tie correction and continuity
/// correction is used. `statistic` is U of the first group, `effect` the rank-biserial
/// correlation `1 - 2U / (n1 n2)`: +1 when every value of the SECOND group is above every
/// value of the first, -1 for the opposite, 0 for no tendency.
pub fn mann_whitney(a: &[f64], b: &[f64]) -> Result<TestResult> {
    let first = Group { name: "first".into(), values: a.to_vec() };
    let second = Group { name: "second".into(), values: b.to_vec() };
    mann_whitney_groups(&first, &second)
}

/// [`mann_whitney`] of two named groups: the notes use the names.
fn mann_whitney_groups(first: &Group, second: &Group) -> Result<TestResult> {
    let groups = [first.clone(), second.clone()];
    let used = with_data(&groups)?;
    let (a, b) = (&first.values, &second.values);
    let (n1, n2) = (a.len(), b.len());
    let pooled: Vec<f64> = a.iter().chain(b).copied().collect();
    let (ranks, ties) = rank_with_ties(&pooled);

    // U of the first group: U1 = R1 - n1 (n1 + 1) / 2, R1 = sum of the ranks of group 1,
    // n1 = its size. The subtracted number is the smallest rank sum the group can have
    // (ranks 1 to n1), so U1 runs from 0 to n1 * n2. It is the number of pairs (one value of
    // each group) in which the first group is larger; a tie counts one half.
    // Example: 1,2,3 against 4,5,6: R1 = 6, U1 = 6 - 6 = 0.
    let r1: f64 = ranks[..n1].iter().sum();
    let u = r1 - (n1 * (n1 + 1)) as f64 / 2.0;
    let pairs = n1 as f64 * n2 as f64;
    // Rank-biserial correlation = 1 - 2 U1 / (n1 n2): the share of pairs in which the second
    // group is larger minus the share in which the first is larger. Example: U1 = 0 gives 1.
    let effect = (1.0 - 2.0 * u / pairs).clamp(-1.0, 1.0);

    let count = pooled.len();
    let all_equal = ties.first() == Some(&count);
    // With equal values the quick counting rule for U does not hold; every arrangement is
    // then counted one by one, when there are few enough.
    let permute = !ties.is_empty() && !all_equal && arrangements(&[n1, n2]) <= EXACT_ARRANGEMENTS;
    let exact = permute || (ties.is_empty() && n1.saturating_mul(n2) <= EXACT_LIMIT);
    let p = if permute {
        exact_rank_p(&ranks, &[n1, n2])
    } else if exact {
        exact_p(u, n1, n2)
    } else if all_equal {
        1.0
    } else {
        // Normal approximation: without a real difference U scatters around its middle
        //   mean = n1 n2 / 2
        // with the variance (width squared), corrected for ties,
        //   variance = n1 n2 / 12 * ((N + 1) - sum(t^3 - t) / (N (N - 1)))
        // N = n1 + n2, t = number of specimens sharing one value.
        // z = (|U1 - mean| - 0.5) / sqrt(variance) is the distance from the middle in units
        // of that width. The 0.5 ("continuity correction") is there because U moves in
        // steps while the bell curve is smooth; z is not allowed below 0.
        // p = 2 * P(Z > z), at most 1 (both directions).
        // Example: 1,2,2 against 2,3,4: U1 = 1, mean 4.5, variance 4.65, z = 1.39, p = 0.164.
        let total = count as f64;
        let mean = pairs / 2.0;
        let variance = pairs / 12.0 * ((total + 1.0) - tie_sum(&ties) / (total * (total - 1.0)));
        let z = ((u - mean).abs() - 0.5).max(0.0) / variance.sqrt();
        (2.0 * normal_sf(z)).min(1.0)
    };

    let mut notes = Vec::new();
    let floor = smallest_exact_p(n1, n2);
    if all_equal {
        notes.push("All values are equal, so there is nothing to compare: p is set to 1.".to_string());
    } else if exact {
        notes.push("Exact p-value: every possible arrangement of the ranks was counted.".to_string());
    } else {
        let why = if ties.is_empty() { "The groups are large" } else { "Some values are equal" };
        notes.push(format!("{why}: the p-value uses a normal approximation."));
        if n1.min(n2) < 8 {
            notes.push("With groups this small the approximation is rough.".to_string());
        }
        if p < floor {
            notes.push(format!(
                "This approximate p is lower than an exact rank test can give for {n1} and {n2} specimens ({}): do not rely on it.",
                number(floor, 3)
            ));
        }
    }
    notes.extend(two_group_limit(n1, n2));
    notes.push(format!(
        "Effect size: +1 = every value of \"{b}\" is above \"{a}\", -1 = the reverse, 0 = no tendency. U is counted for \"{a}\".",
        a = first.name,
        b = second.name
    ));
    notes.extend(common_notes(&used, p));

    Ok(TestResult { test: "Mann-Whitney U", statistic: u, df: None, p, exact, effect: Some(effect), notes })
}

/// Holm step-down adjustment of several p-values. The result is in the order of the input.
///
/// Why: with many tests, some small p-value appears by chance. Holm raises the p-values so
/// that the chance of even one false finding among all tests stays at the chosen level.
///
/// Rule: sort the `m` values from small to large. The smallest is multiplied by `m`, the
/// next by `m - 1`, and so on; the largest by 1. An adjusted value may not be smaller than
/// the one before it, and none may exceed 1.
/// Example: 0.01, 0.04, 0.03 -> sorted 0.01, 0.03, 0.04 -> 0.03, 0.06, 0.04 -> the last is
/// raised to 0.06 -> in the input order 0.03, 0.06, 0.06.
///
/// A NaN input (no p-value) stays NaN and does not count as a test.
pub fn holm(p: &[f64]) -> Vec<f64> {
    let mut order: Vec<usize> = (0..p.len()).filter(|&i| !p[i].is_nan()).collect();
    order.sort_by(|&i, &j| p[i].total_cmp(&p[j]));
    let m = order.len();
    let mut out = vec![f64::NAN; p.len()];
    let mut highest = 0.0f64;
    for (step, &i) in order.iter().enumerate() {
        // adjusted = max(previous adjusted, (m - step) * p), capped at 1.
        highest = highest.max((m - step) as f64 * p[i]).min(1.0);
        out[i] = highest;
    }
    out
}

/// All pairs of groups with [`mann_whitney`], with Holm-adjusted p-values. Order: (0,1),
/// (0,2), ..., (1,2), ... . Empty groups are left out. See also [`pairwise_notes`].
pub fn pairwise(groups: &[Group]) -> Result<Vec<PairResult>> {
    let used = with_data(groups)?;
    let mut out = Vec::new();
    for (i, a) in used.iter().enumerate() {
        for b in &used[i + 1..] {
            let r = mann_whitney(&a.values, &b.values)?;
            out.push(PairResult { a: a.name.clone(), b: b.name.clone(), u: r.statistic, p: r.p, p_holm: f64::NAN, exact: r.exact });
        }
    }
    let adjusted = holm(&out.iter().map(|r| r.p).collect::<Vec<_>>());
    for (r, p) in out.iter_mut().zip(adjusted) {
        r.p_holm = p;
    }
    Ok(out)
}

/// The limits of the pair table of [`pairwise`] in plain language, to show next to it.
pub fn pairwise_notes(groups: &[Group]) -> Result<Vec<String>> {
    let used = with_data(groups)?;
    let pairs = used.len() * (used.len() - 1) / 2;
    let mut notes = skipped_notes(groups);
    notes.push(format!("The adjusted p-values (Holm) account for {pairs} pair(s) of groups tested together."));
    notes.extend(pair_limit(&sizes_of(&used)));
    let pooled: Vec<f64> = used.iter().flat_map(|g| g.values.iter().copied()).collect();
    if !rank_with_ties(&pooled).1.is_empty() {
        notes.push("Some values are equal: they share the average rank. The column kind says for each pair if its p-value is exact.".to_string());
    }
    Ok(notes)
}

/// The test for the comparison screen: 2 groups with values -> Mann-Whitney, 3 or more ->
/// Kruskal-Wallis. An error when fewer than 2 groups have values.
pub fn compare(groups: &[Group]) -> Result<TestResult> {
    let used = with_data(groups)?;
    if used.len() > 2 {
        return kruskal_wallis(groups);
    }
    let mut result = mann_whitney_groups(used[0], used[1])?;
    let mut notes = skipped_notes(groups);
    notes.append(&mut result.notes);
    result.notes = notes;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(name: &str, values: &[f64]) -> Group {
        Group { name: name.into(), values: values.to_vec() }
    }

    fn three() -> Vec<Group> {
        vec![group("A", &[214.0, 188.0, 243.0, 201.0]), group("B", &[96.0, 131.0, 88.0, 117.0]), group("C", &[12.0, 31.0, 8.0, 19.0])]
    }

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} is not {b}");
    }

    fn has_note(r: &TestResult, part: &str) -> bool {
        r.notes.iter().any(|n| n.contains(part))
    }

    #[test]
    fn ranks_and_ties() {
        assert_eq!(rank_with_ties(&[7.0, 3.0, 7.0, 9.0]), (vec![2.5, 1.0, 2.5, 4.0], vec![2]));
        assert_eq!(rank_with_ties(&[5.0, 5.0, 5.0]), (vec![2.0; 3], vec![3]));
        assert_eq!(rank_with_ties(&[1.0, 2.0, 2.0, 3.0, 3.0, 3.0]), (vec![1.0, 2.5, 2.5, 5.0, 5.0, 5.0], vec![2, 3]));
        assert_eq!(rank_with_ties(&[-0.0, 0.0]), (vec![1.5, 1.5], vec![2]));
        assert_eq!(rank_with_ties(&[]), (vec![], vec![]));
        assert_eq!(rank_with_ties(&[f64::NAN, f64::NAN]).1, Vec::<usize>::new());
    }

    #[test]
    fn kruskal_wallis_separated_groups() {
        let r = kruskal_wallis(&three()).unwrap();
        let h = 12.0 / (12.0 * 13.0) * (100.0 + 676.0 + 1764.0) / 4.0 - 3.0 * 13.0;
        assert_eq!(r.test, "Kruskal-Wallis");
        close(r.statistic, h, 1e-12);
        close(r.statistic, 9.846153846153847, 1e-12);
        assert_eq!(r.df, Some(2));
        // Exact: 12! / (4! 4! 4!) = 34 650 ways to deal the specimens into the groups; only
        // the 3! = 6 ways that keep the three blocks of ranks together are this far apart.
        close(r.p, 6.0 / 34650.0, 1e-15);
        assert!(r.exact);
        close(r.effect.unwrap(), h / 11.0, 1e-12);
        assert!(has_note(&r, "all 34650 ways"));
        // The chi-square curve would have given exp(-H / 2) = 0.0073 here: far too large.
        close(chi_square_sf(h, 2.0), 0.007277, 1e-6);

        // Three groups of 6 have 17 153 136 ways: too many to count, so the curve is used.
        let big: Vec<Group> = (0..3).map(|g| group("g", &(0..6).map(|i| f64::from(g * 6 + i)).collect::<Vec<_>>())).collect();
        let r = kruskal_wallis(&big).unwrap();
        let h = 12.0 / (18.0 * 19.0) * (441.0 + 3249.0 + 8649.0) / 6.0 - 3.0 * 19.0;
        close(r.statistic, h, 1e-12);
        close(r.p, (-h / 2.0).exp(), 1e-12);
        assert!(!r.exact && has_note(&r, "chi-square approximation"));
        let r = kruskal_wallis(&three()).unwrap();
        assert!(has_note(&r, "not which one"));
        // 3 pairs * 2/70 = 0.0857: no pair can pass.
        assert!(has_note(&r, "lowest possible: 0.0857"));
    }

    #[test]
    fn kruskal_wallis_with_ties() {
        let g = [group("A", &[1.0, 2.0, 2.0]), group("B", &[3.0, 3.0, 4.0]), group("C", &[5.0, 6.0, 6.0])];
        let r = kruskal_wallis(&g).unwrap();
        // Rank sums 6, 15, 24; N = 9; three pairs of equal values.
        let raw = 12.0 / 90.0 * (36.0 + 225.0 + 576.0) / 3.0 - 30.0;
        let c = 1.0 - 18.0 / 720.0;
        close(raw, 7.2, 1e-12);
        close(r.statistic, raw / c, 1e-12);
        // Exact: 9! / (3! 3! 3!) = 1680 ways, 6 of them keep the three blocks together.
        close(r.p, 6.0 / 1680.0, 1e-15);
        assert!(r.exact && has_note(&r, "equal"));
    }

    #[test]
    fn kruskal_wallis_edge_cases() {
        let r = kruskal_wallis(&[group("A", &[2.0, 2.0]), group("B", &[2.0, 2.0, 2.0]), group("C", &[2.0])]).unwrap();
        assert_eq!((r.statistic, r.p, r.effect, r.df), (0.0, 1.0, None, Some(2)));
        assert!(has_note(&r, "All values are equal") && has_note(&r, "single specimen"));

        let mut g = three();
        g.insert(1, group("empty", &[]));
        let r = kruskal_wallis(&g).unwrap();
        assert_eq!(r.df, Some(2));
        assert!(has_note(&r, "\"empty\" has no values"));
        close(r.statistic, 9.846153846153847, 1e-12);

        // Five or more per group: no small-group warning.
        let r = kruskal_wallis(&[group("A", &[1.0, 2.0, 3.0, 4.0, 5.0]), group("B", &[6.0, 7.0, 8.0, 9.0, 10.0])]).unwrap();
        assert!(!has_note(&r, "Only") && !r.notes.is_empty());

        assert!(kruskal_wallis(&[]).is_err());
        assert!(kruskal_wallis(&[group("A", &[1.0, 2.0])]).is_err());
        assert!(kruskal_wallis(&[group("A", &[1.0]), group("B", &[])]).is_err());
        assert!(kruskal_wallis(&[group("A", &[1.0]), group("B", &[f64::NAN])]).is_err());
        assert!(kruskal_wallis(&[group("A", &[f64::INFINITY]), group("B", &[1.0])]).is_err());
    }

    #[test]
    fn mann_whitney_exact() {
        let r = mann_whitney(&[1.0, 2.0, 3.0], &[4.0, 5.0, 6.0]).unwrap();
        assert_eq!((r.test, r.statistic, r.df, r.exact, r.effect), ("Mann-Whitney U", 0.0, None, true, Some(1.0)));
        close(r.p, 2.0 / 20.0, 1e-15);
        assert!(has_note(&r, "impossible") && has_note(&r, "Exact"));

        let r = mann_whitney(&[5.0, 6.0, 7.0, 8.0], &[1.0, 2.0, 3.0, 4.0]).unwrap();
        assert_eq!((r.statistic, r.effect), (16.0, Some(-1.0)));
        close(r.p, 2.0 / 70.0, 1e-15);
        assert!(!has_note(&r, "impossible"));

        // U in the middle: the doubled tail would pass 1 and is capped.
        let r = mann_whitney(&[1.0, 4.0], &[2.0, 3.0]).unwrap();
        assert_eq!((r.statistic, r.p, r.effect), (2.0, 1.0, Some(0.0)));
        let r = mann_whitney(&[1.0], &[2.0]).unwrap();
        assert_eq!(r.p, 1.0);
    }

    /// The counting rule against a direct enumeration of all arrangements.
    #[test]
    fn u_distribution_against_enumeration() {
        for n1 in 1..=6usize {
            for n2 in 1..=6usize {
                let total = n1 + n2;
                let mut counts = vec![0.0; n1 * n2 + 1];
                for set in 0u32..1 << total {
                    if set.count_ones() as usize != n1 {
                        continue;
                    }
                    // Positions of the set bits are the ranks (from 0) of group A.
                    let rank_sum: usize = (0..total).filter(|i| set >> i & 1 == 1).map(|i| i + 1).sum();
                    counts[rank_sum - n1 * (n1 + 1) / 2] += 1.0;
                }
                assert_eq!(u_distribution(n1, n2), counts, "{n1} {n2}");
            }
        }
        // 20 and 20 is the largest balanced exact case: C(40, 20) arrangements.
        assert_eq!(u_distribution(20, 20).iter().sum::<f64>(), 137_846_528_820.0);
        assert_eq!(u_distribution(1, 400).len(), 401);
    }

    #[test]
    fn mann_whitney_with_ties() {
        let r = mann_whitney(&[1.0, 2.0, 2.0], &[2.0, 3.0, 4.0]).unwrap();
        // Small groups with equal values: every arrangement is counted.
        // Ranks 1, 3, 3, 3, 5, 6; group 1 holds 1, 3, 3 (sum 7, the middle is 10.5). Of the
        // 20 ways to choose 3 ranks, 3 have a sum of 7 or less and 3 a sum of 14 or more.
        assert!(r.exact);
        assert_eq!(r.statistic, 1.0);
        close(r.p, 6.0 / 20.0, 1e-15);
        close(r.effect.unwrap(), 1.0 - 2.0 / 9.0, 1e-15);
        assert!(has_note(&r, "Exact p-value"));

        // Fully separated with equal values: 2 of 20 ways, the smallest p of 3 against 3.
        // (The normal approximation gave 0.047 here, which no exact test can reach.)
        let r = mann_whitney(&[1.0, 1.0, 1.0], &[2.0, 2.0, 2.0]).unwrap();
        close(r.p, 0.1, 1e-15);
        assert!(r.exact && has_note(&r, "a result below 0.05 is impossible"));

        // 12 against 12 with equal values: C(24, 12) = 2 704 156 ways are too many to
        // count, so the normal approximation with the tie correction is used.
        let a: Vec<f64> = (0..12).map(f64::from).collect();
        let b: Vec<f64> = (6..18).map(f64::from).collect();
        let r = mann_whitney(&a, &b).unwrap();
        assert!(!r.exact && has_note(&r, "Some values are equal"));
        // By hand: U1 = 18, middle 72, six pairs of equal values (tie sum 36),
        // variance = 144 / 12 * (25 - 36 / (24 * 23)) = 299.217..., z = (54 - 0.5) / sqrt(variance).
        assert_eq!(r.statistic, 18.0);
        let variance: f64 = 144.0 / 12.0 * (25.0 - 36.0 / (24.0 * 23.0));
        close(r.p, 2.0 * normal_sf(53.5 / variance.sqrt()), 1e-14);

        let r = mann_whitney(&[3.0, 3.0], &[3.0, 3.0]).unwrap();
        assert_eq!((r.p, r.statistic, r.effect), (1.0, 2.0, Some(0.0)));
        assert!(has_note(&r, "All values are equal"));
    }

    #[test]
    fn mann_whitney_large_groups_and_errors() {
        let a: Vec<f64> = (0..21).map(f64::from).collect();
        let b: Vec<f64> = (0..20).map(|i| f64::from(i) + 100.0).collect();
        let r = mann_whitney(&a, &b).unwrap();
        assert!(!r.exact && r.p > 0.0 && r.p < 1e-6);
        assert!(has_note(&r, "large"));
        assert!(mann_whitney(&a[..20], &b).unwrap().exact);

        assert!(mann_whitney(&[], &[1.0]).is_err());
        assert!(mann_whitney(&[1.0], &[]).is_err());
        assert!(mann_whitney(&[1.0], &[f64::NAN]).is_err());
    }

    #[test]
    fn holm_adjustment() {
        let out = holm(&[0.01, 0.04, 0.03]);
        for (got, want) in out.iter().zip([0.03, 0.06, 0.06]) {
            close(*got, want, 1e-15);
        }
        assert_eq!(holm(&[0.6, 0.7]), vec![1.0, 1.0]);
        assert_eq!(holm(&[0.2]), vec![0.2]);
        assert!(holm(&[]).is_empty());
        let out = holm(&[f64::NAN, 0.02, 0.5]);
        assert!(out[0].is_nan());
        assert_eq!((out[1], out[2]), (0.04, 0.5));
    }

    #[test]
    fn all_pairs() {
        let mut g = three();
        g.push(group("empty", &[]));
        let r = pairwise(&g).unwrap();
        let names: Vec<(&str, &str)> = r.iter().map(|p| (p.a.as_str(), p.b.as_str())).collect();
        assert_eq!(names, [("A", "B"), ("A", "C"), ("B", "C")]);
        for pair in &r {
            assert_eq!(pair.u, 16.0);
            assert!(pair.exact);
            close(pair.p, 2.0 / 70.0, 1e-15);
            close(pair.p_holm, 6.0 / 70.0, 1e-15);
        }
        let notes = pairwise_notes(&g).unwrap();
        assert!(notes.iter().any(|n| n.contains("3 pair(s)")));
        assert!(notes.iter().any(|n| n.contains("lowest possible: 0.0857")));
        assert!(notes.iter().any(|n| n.contains("\"empty\"")));
        assert!(!notes.iter().any(|n| n.contains("equal")));
        assert!(pairwise(&g[..1]).is_err());
        assert!(pairwise_notes(&g[..1]).is_err());
        assert!(pairwise(&[group("A", &[f64::NAN]), group("B", &[1.0])]).is_err());
    }

    #[test]
    fn warning_for_planned_group_sizes_is_the_note_of_the_comparison() {
        // 3 against 3 cannot go below 0.1; 4 against 4 can reach 2/70.
        assert!(group_size_warning(&[3, 3]).unwrap().contains("smallest possible exact p is 0.1:"));
        assert_eq!(group_size_warning(&[4, 4]), None);
        // three groups of 4: 3 pairs x 2/70 = 0.0857
        assert!(group_size_warning(&[4, 4, 4]).unwrap().contains("lowest possible: 0.0857"));
        assert_eq!(group_size_warning(&[8, 8, 8]), None);
        // nothing to compare, and empty groups do not count
        for none in [&[][..], &[3], &[3, 0], &[0, 0, 0]] {
            assert_eq!(group_size_warning(none), None, "{none:?}");
        }
        assert_eq!(group_size_warning(&[3, 0, 3]), group_size_warning(&[3, 3]));
        // word for word the note that the comparison of data of these sizes gives
        let two = [group("A", &[1.0, 2.0, 3.0]), group("B", &[4.0, 5.0, 6.0])];
        assert!(compare(&two).unwrap().notes.contains(&group_size_warning(&[3, 3]).unwrap()));
        assert!(pairwise_notes(&three()).unwrap().contains(&group_size_warning(&[4, 4, 4]).unwrap()));
    }

    #[test]
    fn smallest_possible_p() {
        close(smallest_exact_p(3, 3), 0.1, 1e-15);
        close(smallest_exact_p(4, 4), 2.0 / 70.0, 1e-15);
        close(smallest_exact_p(3, 5), 2.0 / 56.0, 1e-15);
        assert_eq!(smallest_exact_p(1, 1), 1.0);
    }

    #[test]
    fn compare_chooses_the_test() {
        let g = three();
        assert_eq!(compare(&g).unwrap(), kruskal_wallis(&g).unwrap());

        let two = [group("low", &[1.0, 2.0, 3.0]), group("none", &[]), group("high", &[4.0])];
        let r = compare(&two).unwrap();
        assert_eq!(r.test, "Mann-Whitney U");
        assert_eq!(r.statistic, 0.0);
        assert!(has_note(&r, "every value of \"high\" is above \"low\""));
        assert!(has_note(&r, "Group \"high\" has a single specimen"));
        assert!(has_note(&r, "\"none\" has no values"));

        assert!(compare(&[]).is_err());
        assert!(compare(&[group("A", &[1.0]), group("B", &[])]).is_err());
        assert!(compare(&[group("A", &[1.0]), group("B", &[f64::NAN])]).is_err());
    }
}
