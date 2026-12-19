pub mod reference {
    pub fn clamp(value: i32, low: i32, high: i32) -> i32 {
        if value < low {
            low
        } else if value > high {
            high
        } else {
            value
        }
    }

    pub fn midpoint(a: i32, b: i32) -> i32 {
        ((i64::from(a) + i64::from(b)) / 2) as i32
    }

    pub fn digit_sum(mut n: u32) -> u32 {
        let mut sum = 0;
        while n > 0 {
            sum += n % 10;
            n /= 10;
        }
        sum
    }

    pub fn mul_mod(a: u64, b: u64, m: u64) -> u64 {
        ((u128::from(a) * u128::from(b)) % u128::from(m)) as u64
    }
}

pub mod port {
    pub fn clamp(value: i32, low: i32, high: i32) -> i32 {
        value.min(high).max(low)
    }

    pub fn midpoint(a: i32, b: i32) -> i32 {
        a.wrapping_add(b) / 2
    }

    pub fn digit_sum(n: u32) -> u32 {
        (0..10).map(|i| n / 10u32.pow(i) % 10).sum()
    }

    pub fn mul_mod(a: u64, b: u64, m: u64) -> u64 {
        let (mut a, mut b, mut out) = (a % m, b, 0u64);
        while b > 0 {
            if b & 1 == 1 {
                out = ((u128::from(out) + u128::from(a)) % u128::from(m)) as u64;
            }
            a = ((u128::from(a) * 2) % u128::from(m)) as u64;
            b >>= 1;
        }
        out
    }
}

#[cfg(kani)]
mod checks {
    use super::{port, reference};

    #[kani::proof]
    fn equal_clamp() {
        let (value, low, high) = (kani::any(), kani::any(), kani::any());
        kani::assume(low <= high);
        assert_eq!(port::clamp(value, low, high), reference::clamp(value, low, high));
    }

    #[kani::proof]
    fn clamp_without_its_assumption() {
        let (value, low, high) = (kani::any(), kani::any(), kani::any());
        assert_eq!(port::clamp(value, low, high), reference::clamp(value, low, high));
    }

    #[kani::proof]
    fn overflowing_midpoint() {
        let (a, b) = (kani::any(), kani::any());
        assert_eq!(port::midpoint(a, b), reference::midpoint(a, b));
    }

    #[kani::proof]
    #[kani::unwind(12)]
    fn equal_digit_sum() {
        let n = kani::any();
        kani::assume(n < 10_000);
        assert_eq!(port::digit_sum(n), reference::digit_sum(n));
    }

    #[kani::proof]
    #[kani::unwind(3)]
    fn digit_sum_with_too_small_a_bound() {
        let n = kani::any();
        assert_eq!(port::digit_sum(n), reference::digit_sum(n));
    }

    #[kani::proof]
    #[kani::unwind(66)]
    fn hard_mul_mod() {
        let (a, b, m) = (kani::any(), kani::any(), kani::any());
        kani::assume(m > 0);
        assert_eq!(port::mul_mod(a, b, m), reference::mul_mod(a, b, m));
    }
}

#[cfg(test)]
mod tests {
    use super::{port, reference};

    #[test]
    fn ordinary_inputs_do_not_show_the_midpoint_overflow() {
        for a in -1000..1000 {
            assert_eq!(port::midpoint(a, 7), reference::midpoint(a, 7));
        }
        assert_ne!(port::midpoint(i32::MAX, 1), reference::midpoint(i32::MAX, 1));
    }

    #[test]
    fn the_equal_pairs_agree_on_samples() {
        for n in [0, 9, 10, 9999, u32::MAX] {
            assert_eq!(port::digit_sum(n), reference::digit_sum(n));
        }
        assert_eq!(port::mul_mod(u64::MAX, 3, 1000), reference::mul_mod(u64::MAX, 3, 1000));
        assert_eq!(port::clamp(5, 1, 3), reference::clamp(5, 1, 3));
    }
}
