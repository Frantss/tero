use core::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Wide([u64; 4]);

impl Wide {
    pub(super) const ZERO: Wide = Wide([0; 4]);

    pub(super) fn from_u128(value: u128) -> Wide {
        Wide([value as u64, (value >> 64) as u64, 0, 0])
    }

    pub(super) fn to_u128(self) -> Option<u128> {
        if self.0[2] != 0 || self.0[3] != 0 {
            return None;
        }
        Some(u128::from(self.0[0]) | (u128::from(self.0[1]) << 64))
    }

    pub(super) fn is_odd(&self) -> bool {
        self.0[0] & 1 == 1
    }

    pub(super) fn compare(&self, other: &Wide) -> Ordering {
        for index in (0..4).rev() {
            match self.0[index].cmp(&other.0[index]) {
                Ordering::Equal => {}
                order => return order,
            }
        }
        Ordering::Equal
    }

    pub(super) fn add(self, other: Wide) -> Wide {
        let mut limbs = [0u64; 4];
        let mut carry = false;
        for (index, limb) in limbs.iter_mut().enumerate() {
            let (sum, first) = self.0[index].overflowing_add(other.0[index]);
            let (sum, second) = sum.overflowing_add(u64::from(carry));
            *limb = sum;
            carry = first || second;
        }
        Wide(limbs)
    }

    pub(super) fn subtract(self, other: Wide) -> Wide {
        let mut limbs = [0u64; 4];
        let mut borrow = false;
        for (index, limb) in limbs.iter_mut().enumerate() {
            let (difference, first) = self.0[index].overflowing_sub(other.0[index]);
            let (difference, second) = difference.overflowing_sub(u64::from(borrow));
            *limb = difference;
            borrow = first || second;
        }
        Wide(limbs)
    }

    pub(super) fn multiply_small(self, factor: u64) -> Wide {
        let mut limbs = [0u64; 4];
        let mut carry: u128 = 0;
        for (index, limb) in limbs.iter_mut().enumerate() {
            let product = u128::from(self.0[index]) * u128::from(factor) + carry;
            *limb = product as u64;
            carry = product >> 64;
        }
        Wide(limbs)
    }

    pub(super) fn multiply(left: u128, right: u128) -> Wide {
        let left = [left as u64, (left >> 64) as u64];
        let right = [right as u64, (right >> 64) as u64];
        let mut limbs = [0u64; 4];
        for (i, left_limb) in left.iter().enumerate() {
            let mut carry: u128 = 0;
            for (j, right_limb) in right.iter().enumerate() {
                let current = u128::from(limbs[i + j])
                    + u128::from(*left_limb) * u128::from(*right_limb)
                    + carry;
                limbs[i + j] = current as u64;
                carry = current >> 64;
            }
            limbs[i + 2] = carry as u64;
        }
        Wide(limbs)
    }

    pub(super) fn divide_small(self, divisor: u64) -> (Wide, u64) {
        let mut limbs = [0u64; 4];
        let mut remainder: u128 = 0;
        for index in (0..4).rev() {
            let current = (remainder << 64) | u128::from(self.0[index]);
            limbs[index] = (current / u128::from(divisor)) as u64;
            remainder = current % u128::from(divisor);
        }
        (Wide(limbs), remainder as u64)
    }

    pub(super) fn divide(self, divisor: u128) -> (Wide, u128) {
        let mut limbs = [0u64; 4];
        let mut remainder: u128 = 0;
        for bit in (0..256).rev() {
            let incoming = (self.0[bit / 64] >> (bit % 64)) & 1;
            remainder = (remainder << 1) | u128::from(incoming);
            if remainder >= divisor {
                remainder -= divisor;
                limbs[bit / 64] |= 1 << (bit % 64);
            }
        }
        (Wide(limbs), remainder)
    }

    pub(super) fn digits(self) -> u32 {
        let mut count = 0;
        let mut rest = self;
        while rest != Wide::ZERO {
            rest = rest.divide_small(10).0;
            count += 1;
        }
        count
    }
}
