// Generated from wl82.svd by tools/wl82-pac-gen with fm1-rust/svd2rust (raw access).
#[allow(unused_imports)]
use generic::*;
#[doc = r"Common register and bit access and modify traits"]
pub mod generic {
    use core::marker;
    #[doc = " Peripheral data"]
    pub trait PeripheralSpec {
        #[doc = " RegisterBlock associated with peripheral"]
        type RB;
        #[doc = " Address of the register block"]
        const ADDRESS: usize;
        #[doc = " Debug name"]
        const NAME: &'static str;
    }
    unsafe impl<PER: PeripheralSpec> Send for Periph<PER> {}
    impl<PER: PeripheralSpec> core::fmt::Debug for Periph<PER> {
        fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
            f.debug_struct(PER::NAME).finish()
        }
    }
    impl<PER: PeripheralSpec> Periph<PER> {
        #[doc = " Steal an instance of this peripheral"]
        #[doc = ""]
        #[doc = " # Safety"]
        #[doc = ""]
        #[doc = " Ensure that the new instance of the peripheral cannot be used in a way"]
        #[doc = " that may race with any existing instances, for example by only"]
        #[doc = " accessing read-only or write-only registers, or by consuming the"]
        #[doc = " original peripheral and using critical sections to coordinate"]
        #[doc = " access between multiple new instances."]
        #[doc = ""]
        #[doc = " Additionally, other software such as HALs may rely on only one"]
        #[doc = " peripheral instance existing to ensure memory safety; ensure"]
        #[doc = " no stolen instances are passed to such software."]
        pub unsafe fn steal() -> Self {
            Self {
                _marker: marker::PhantomData,
            }
        }
    }
    #[doc = " Raw register type (`u8`, `u16`, `u32`, ...)"]
    pub trait RawReg:
        Copy
        + From<bool>
        + core::ops::BitOr<Output = Self>
        + core::ops::BitAnd<Output = Self>
        + core::ops::BitOrAssign
        + core::ops::BitAndAssign
        + core::ops::Not<Output = Self>
        + core::ops::Shl<u8, Output = Self>
    {
        #[doc = " Mask for bits of width `WI`"]
        fn mask<const WI: u8>() -> Self;
        #[doc = " `0`"]
        const ZERO: Self;
        #[doc = " `1`"]
        const ONE: Self;
    }
    macro_rules! raw_reg {
        ($ U : ty , $ size : literal , $ mask : ident) => {
            impl RawReg for $U {
                #[inline(always)]
                fn mask<const WI: u8>() -> Self {
                    $mask::<WI>()
                }
                const ZERO: Self = 0;
                const ONE: Self = 1;
            }
            const fn $mask<const WI: u8>() -> $U {
                <$U>::MAX >> ($size - WI)
            }
            impl FieldSpec for $U {
                type Ux = $U;
            }
        };
    }
    raw_reg!(u8, 8, mask_u8);
    raw_reg!(u16, 16, mask_u16);
    raw_reg!(u32, 32, mask_u32);
    raw_reg!(u64, 64, mask_u64);
    #[doc = " Raw register type"]
    pub trait RegisterSpec {
        #[doc = " Raw register type (`u8`, `u16`, `u32`, ...)."]
        type Ux: RawReg;
    }
    #[doc = " Raw field type"]
    pub trait FieldSpec: Sized {
        #[doc = " Raw field type (`u8`, `u16`, `u32`, ...)."]
        type Ux: Copy + core::fmt::Debug + PartialEq + From<Self>;
    }
    #[doc = " Marker for fields with fixed values"]
    pub trait IsEnum: FieldSpec {}
    #[doc = " Trait implemented by readable registers to enable the `read` method."]
    #[doc = ""]
    #[doc = " Registers marked with `Writable` can be also be `modify`'ed."]
    pub trait Readable: RegisterSpec {}
    #[doc = " Trait implemented by writeable registers."]
    #[doc = ""]
    #[doc = " This enables the  `write`, `write_with_zero` and `reset` methods."]
    #[doc = ""]
    #[doc = " Registers marked with `Readable` can be also be `modify`'ed."]
    pub trait Writable: RegisterSpec {
        #[doc = " Is it safe to write any bits to register"]
        type Safety;
        #[doc = " Specifies the register bits that are not changed if you pass `1` and are changed if you pass `0`"]
        const ZERO_TO_MODIFY_FIELDS_BITMAP: Self::Ux = Self::Ux::ZERO;
        #[doc = " Specifies the register bits that are not changed if you pass `0` and are changed if you pass `1`"]
        const ONE_TO_MODIFY_FIELDS_BITMAP: Self::Ux = Self::Ux::ZERO;
    }
    #[doc = " Reset value of the register."]
    #[doc = ""]
    #[doc = " This value is the initial value for the `write` method. It can also be directly written to the"]
    #[doc = " register by using the `reset` method."]
    pub trait Resettable: RegisterSpec {
        #[doc = " Reset value of the register."]
        const RESET_VALUE: Self::Ux = Self::Ux::ZERO;
        #[doc = " Reset value of the register."]
        #[inline(always)]
        fn reset_value() -> Self::Ux {
            Self::RESET_VALUE
        }
    }
    #[doc(hidden)]
    pub mod raw {
        use super::{BitM, FieldSpec, RegisterSpec, Unsafe, Writable, marker};
        pub struct R<REG: RegisterSpec> {
            pub(crate) bits: REG::Ux,
            pub(super) _reg: marker::PhantomData<REG>,
        }
        pub struct W<REG: RegisterSpec> {
            #[doc = "Writable bits"]
            pub(crate) bits: REG::Ux,
            pub(super) _reg: marker::PhantomData<REG>,
        }
        pub struct FieldReader<FI = u8>
        where
            FI: FieldSpec,
        {
            pub(crate) bits: FI::Ux,
            _reg: marker::PhantomData<FI>,
        }
        impl<FI: FieldSpec> FieldReader<FI> {
            #[doc = " Creates a new instance of the reader."]
            #[allow(unused)]
            #[inline(always)]
            pub(crate) const fn new(bits: FI::Ux) -> Self {
                Self {
                    bits,
                    _reg: marker::PhantomData,
                }
            }
        }
        pub struct BitReader<FI = bool> {
            pub(crate) bits: bool,
            _reg: marker::PhantomData<FI>,
        }
        impl<FI> BitReader<FI> {
            #[doc = " Creates a new instance of the reader."]
            #[allow(unused)]
            #[inline(always)]
            pub(crate) const fn new(bits: bool) -> Self {
                Self {
                    bits,
                    _reg: marker::PhantomData,
                }
            }
        }
        #[must_use = "after creating `FieldWriter` you need to call field value setting method"]
        pub struct FieldWriter<'a, REG, const WI: u8, FI = u8, Safety = Unsafe>
        where
            REG: Writable + RegisterSpec,
            FI: FieldSpec,
        {
            pub(crate) w: &'a mut W<REG>,
            pub(crate) o: u8,
            _field: marker::PhantomData<(FI, Safety)>,
        }
        impl<'a, REG, const WI: u8, FI, Safety> FieldWriter<'a, REG, WI, FI, Safety>
        where
            REG: Writable + RegisterSpec,
            FI: FieldSpec,
        {
            #[doc = " Creates a new instance of the writer"]
            #[allow(unused)]
            #[inline(always)]
            pub(crate) fn new(w: &'a mut W<REG>, o: u8) -> Self {
                Self {
                    w,
                    o,
                    _field: marker::PhantomData,
                }
            }
        }
        #[must_use = "after creating `BitWriter` you need to call bit setting method"]
        pub struct BitWriter<'a, REG, FI = bool, M = BitM>
        where
            REG: Writable + RegisterSpec,
            bool: From<FI>,
        {
            pub(crate) w: &'a mut W<REG>,
            pub(crate) o: u8,
            _field: marker::PhantomData<(FI, M)>,
        }
        impl<'a, REG, FI, M> BitWriter<'a, REG, FI, M>
        where
            REG: Writable + RegisterSpec,
            bool: From<FI>,
        {
            #[doc = " Creates a new instance of the writer"]
            #[allow(unused)]
            #[inline(always)]
            pub(crate) fn new(w: &'a mut W<REG>, o: u8) -> Self {
                Self {
                    w,
                    o,
                    _field: marker::PhantomData,
                }
            }
        }
    }
    #[doc = " Register reader."]
    #[doc = ""]
    #[doc = " Result of the `read` methods of registers. Also used as a closure argument in the `modify`"]
    #[doc = " method."]
    pub type R<REG> = raw::R<REG>;
    impl<REG: RegisterSpec> R<REG> {
        #[doc = " Reads raw bits from register."]
        #[inline(always)]
        pub const fn bits(&self) -> REG::Ux {
            self.bits
        }
    }
    impl<REG: RegisterSpec, FI> PartialEq<FI> for R<REG>
    where
        REG::Ux: PartialEq,
        FI: Copy,
        REG::Ux: From<FI>,
    {
        #[inline(always)]
        fn eq(&self, other: &FI) -> bool {
            self.bits.eq(&REG::Ux::from(*other))
        }
    }
    #[doc = " Register writer."]
    #[doc = ""]
    #[doc = " Used as an argument to the closures in the `write` and `modify` methods of the register."]
    pub type W<REG> = raw::W<REG>;
    impl<REG: Writable> W<REG> {
        #[doc = " Writes raw bits to the register."]
        #[doc = ""]
        #[doc = " # Safety"]
        #[doc = ""]
        #[doc = " Passing incorrect value can cause undefined behaviour. See reference manual"]
        #[inline(always)]
        pub unsafe fn bits(&mut self, bits: REG::Ux) -> &mut Self {
            self.bits = bits;
            self
        }
    }
    impl<REG> W<REG>
    where
        REG: Writable<Safety = Safe>,
    {
        #[doc = " Writes raw bits to the register."]
        #[inline(always)]
        pub fn set(&mut self, bits: REG::Ux) -> &mut Self {
            self.bits = bits;
            self
        }
    }
    #[doc = " Field reader."]
    #[doc = ""]
    #[doc = " Result of the `read` methods of fields."]
    pub type FieldReader<FI = u8> = raw::FieldReader<FI>;
    #[doc = " Bit-wise field reader"]
    pub type BitReader<FI = bool> = raw::BitReader<FI>;
    impl<FI: FieldSpec> FieldReader<FI> {
        #[doc = " Reads raw bits from field."]
        #[inline(always)]
        pub const fn bits(&self) -> FI::Ux {
            self.bits
        }
    }
    impl<FI: FieldSpec> core::fmt::Debug for FieldReader<FI> {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            core::fmt::Debug::fmt(&self.bits, f)
        }
    }
    impl<FI> PartialEq<FI> for FieldReader<FI>
    where
        FI: FieldSpec + Copy,
    {
        #[inline(always)]
        fn eq(&self, other: &FI) -> bool {
            self.bits.eq(&FI::Ux::from(*other))
        }
    }
    impl<FI> PartialEq<FI> for BitReader<FI>
    where
        FI: Copy,
        bool: From<FI>,
    {
        #[inline(always)]
        fn eq(&self, other: &FI) -> bool {
            self.bits.eq(&bool::from(*other))
        }
    }
    impl<FI> BitReader<FI> {
        #[doc = " Value of the field as raw bits."]
        #[inline(always)]
        pub const fn bit(&self) -> bool {
            self.bits
        }
        #[doc = " Returns `true` if the bit is clear (0)."]
        #[inline(always)]
        pub const fn bit_is_clear(&self) -> bool {
            !self.bit()
        }
        #[doc = " Returns `true` if the bit is set (1)."]
        #[inline(always)]
        pub const fn bit_is_set(&self) -> bool {
            self.bit()
        }
    }
    impl<FI> core::fmt::Debug for BitReader<FI> {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            core::fmt::Debug::fmt(&self.bits, f)
        }
    }
    #[doc = " Marker for register/field writers which can take any value of specified width"]
    pub struct Safe;
    #[doc = " You should check that value is allowed to pass to register/field writer marked with this"]
    pub struct Unsafe;
    #[doc = " Marker for field writers are safe to write in specified inclusive range"]
    pub struct Range<const MIN: u64, const MAX: u64>;
    #[doc = " Marker for field writers are safe to write in specified inclusive range"]
    pub struct RangeFrom<const MIN: u64>;
    #[doc = " Marker for field writers are safe to write in specified inclusive range"]
    pub struct RangeTo<const MAX: u64>;
    #[doc = " Write field Proxy"]
    pub type FieldWriter<'a, REG, const WI: u8, FI = u8, Safety = Unsafe> =
        raw::FieldWriter<'a, REG, WI, FI, Safety>;
    impl<REG, const WI: u8, FI, Safety> FieldWriter<'_, REG, WI, FI, Safety>
    where
        REG: Writable + RegisterSpec,
        FI: FieldSpec,
    {
        #[doc = " Field width"]
        pub const WIDTH: u8 = WI;
        #[doc = " Field width"]
        #[inline(always)]
        pub const fn width(&self) -> u8 {
            WI
        }
        #[doc = " Field offset"]
        #[inline(always)]
        pub const fn offset(&self) -> u8 {
            self.o
        }
    }
    impl<'a, REG, const WI: u8, FI, Safety> FieldWriter<'a, REG, WI, FI, Safety>
    where
        REG: Writable + RegisterSpec,
        FI: FieldSpec,
        REG::Ux: From<FI::Ux>,
    {
        #[doc = " Writes raw bits to the field"]
        #[doc = ""]
        #[doc = " # Safety"]
        #[doc = ""]
        #[doc = " Passing incorrect value can cause undefined behaviour. See reference manual"]
        #[inline(always)]
        pub unsafe fn bits(self, value: FI::Ux) -> &'a mut W<REG> {
            self.w.bits &= !(REG::Ux::mask::<WI>() << self.o);
            self.w.bits |= (REG::Ux::from(value) & REG::Ux::mask::<WI>()) << self.o;
            self.w
        }
    }
    impl<'a, REG, const WI: u8, FI> FieldWriter<'a, REG, WI, FI, Safe>
    where
        REG: Writable + RegisterSpec,
        FI: FieldSpec,
        REG::Ux: From<FI::Ux>,
    {
        #[doc = " Writes raw bits to the field"]
        #[inline(always)]
        pub fn set(self, value: FI::Ux) -> &'a mut W<REG> {
            unsafe { self.bits(value) }
        }
    }
    impl<'a, REG, const WI: u8, FI, const MIN: u64, const MAX: u64>
        FieldWriter<'a, REG, WI, FI, Range<MIN, MAX>>
    where
        REG: Writable + RegisterSpec,
        FI: FieldSpec,
        REG::Ux: From<FI::Ux>,
        u64: From<FI::Ux>,
    {
        #[doc = " Writes raw bits to the field"]
        #[inline(always)]
        pub fn set(self, value: FI::Ux) -> &'a mut W<REG> {
            {
                let value = u64::from(value);
                assert!(value >= MIN && value <= MAX);
            }
            unsafe { self.bits(value) }
        }
    }
    impl<'a, REG, const WI: u8, FI, const MIN: u64> FieldWriter<'a, REG, WI, FI, RangeFrom<MIN>>
    where
        REG: Writable + RegisterSpec,
        FI: FieldSpec,
        REG::Ux: From<FI::Ux>,
        u64: From<FI::Ux>,
    {
        #[doc = " Writes raw bits to the field"]
        #[inline(always)]
        pub fn set(self, value: FI::Ux) -> &'a mut W<REG> {
            {
                let value = u64::from(value);
                assert!(value >= MIN);
            }
            unsafe { self.bits(value) }
        }
    }
    impl<'a, REG, const WI: u8, FI, const MAX: u64> FieldWriter<'a, REG, WI, FI, RangeTo<MAX>>
    where
        REG: Writable + RegisterSpec,
        FI: FieldSpec,
        REG::Ux: From<FI::Ux>,
        u64: From<FI::Ux>,
    {
        #[doc = " Writes raw bits to the field"]
        #[inline(always)]
        pub fn set(self, value: FI::Ux) -> &'a mut W<REG> {
            {
                let value = u64::from(value);
                assert!(value <= MAX);
            }
            unsafe { self.bits(value) }
        }
    }
    impl<'a, REG, const WI: u8, FI, Safety> FieldWriter<'a, REG, WI, FI, Safety>
    where
        REG: Writable + RegisterSpec,
        FI: IsEnum,
        REG::Ux: From<FI::Ux>,
    {
        #[doc = " Writes `variant` to the field"]
        #[inline(always)]
        pub fn variant(self, variant: FI) -> &'a mut W<REG> {
            unsafe { self.bits(FI::Ux::from(variant)) }
        }
    }
    macro_rules! bit_proxy {
        ($ writer : ident , $ mwv : ident) => {
            #[doc(hidden)]
            pub struct $mwv;
            #[doc = " Bit-wise write field proxy"]
            pub type $writer<'a, REG, FI = bool> = raw::BitWriter<'a, REG, FI, $mwv>;
            impl<'a, REG, FI> $writer<'a, REG, FI>
            where
                REG: Writable + RegisterSpec,
                bool: From<FI>,
            {
                #[doc = " Field width"]
                pub const WIDTH: u8 = 1;
                #[doc = " Field width"]
                #[inline(always)]
                pub const fn width(&self) -> u8 {
                    Self::WIDTH
                }
                #[doc = " Field offset"]
                #[inline(always)]
                pub const fn offset(&self) -> u8 {
                    self.o
                }
                #[doc = " Writes bit to the field"]
                #[inline(always)]
                pub fn bit(self, value: bool) -> &'a mut W<REG> {
                    self.w.bits &= !(REG::Ux::ONE << self.o);
                    self.w.bits |= (REG::Ux::from(value) & REG::Ux::ONE) << self.o;
                    self.w
                }
                #[doc = " Writes `variant` to the field"]
                #[inline(always)]
                pub fn variant(self, variant: FI) -> &'a mut W<REG> {
                    self.bit(bool::from(variant))
                }
            }
        };
    }
    bit_proxy!(BitWriter, BitM);
    bit_proxy!(BitWriter1S, Bit1S);
    bit_proxy!(BitWriter0C, Bit0C);
    bit_proxy!(BitWriter1C, Bit1C);
    bit_proxy!(BitWriter0S, Bit0S);
    bit_proxy!(BitWriter1T, Bit1T);
    bit_proxy!(BitWriter0T, Bit0T);
    impl<'a, REG, FI> BitWriter<'a, REG, FI>
    where
        REG: Writable + RegisterSpec,
        bool: From<FI>,
    {
        #[doc = " Sets the field bit"]
        #[inline(always)]
        pub fn set_bit(self) -> &'a mut W<REG> {
            self.w.bits |= REG::Ux::ONE << self.o;
            self.w
        }
        #[doc = " Clears the field bit"]
        #[inline(always)]
        pub fn clear_bit(self) -> &'a mut W<REG> {
            self.w.bits &= !(REG::Ux::ONE << self.o);
            self.w
        }
    }
    impl<'a, REG, FI> BitWriter1S<'a, REG, FI>
    where
        REG: Writable + RegisterSpec,
        bool: From<FI>,
    {
        #[doc = " Sets the field bit"]
        #[inline(always)]
        pub fn set_bit(self) -> &'a mut W<REG> {
            self.w.bits |= REG::Ux::ONE << self.o;
            self.w
        }
    }
    impl<'a, REG, FI> BitWriter0C<'a, REG, FI>
    where
        REG: Writable + RegisterSpec,
        bool: From<FI>,
    {
        #[doc = " Clears the field bit"]
        #[inline(always)]
        pub fn clear_bit(self) -> &'a mut W<REG> {
            self.w.bits &= !(REG::Ux::ONE << self.o);
            self.w
        }
    }
    impl<'a, REG, FI> BitWriter1C<'a, REG, FI>
    where
        REG: Writable + RegisterSpec,
        bool: From<FI>,
    {
        #[doc = "Clears the field bit by passing one"]
        #[inline(always)]
        pub fn clear_bit_by_one(self) -> &'a mut W<REG> {
            self.w.bits |= REG::Ux::ONE << self.o;
            self.w
        }
    }
    impl<'a, REG, FI> BitWriter0S<'a, REG, FI>
    where
        REG: Writable + RegisterSpec,
        bool: From<FI>,
    {
        #[doc = "Sets the field bit by passing zero"]
        #[inline(always)]
        pub fn set_bit_by_zero(self) -> &'a mut W<REG> {
            self.w.bits &= !(REG::Ux::ONE << self.o);
            self.w
        }
    }
    impl<'a, REG, FI> BitWriter1T<'a, REG, FI>
    where
        REG: Writable + RegisterSpec,
        bool: From<FI>,
    {
        #[doc = "Toggle the field bit by passing one"]
        #[inline(always)]
        pub fn toggle_bit(self) -> &'a mut W<REG> {
            self.w.bits |= REG::Ux::ONE << self.o;
            self.w
        }
    }
    impl<'a, REG, FI> BitWriter0T<'a, REG, FI>
    where
        REG: Writable + RegisterSpec,
        bool: From<FI>,
    {
        #[doc = "Toggle the field bit by passing zero"]
        #[inline(always)]
        pub fn toggle_bit(self) -> &'a mut W<REG> {
            self.w.bits &= !(REG::Ux::ONE << self.o);
            self.w
        }
    }
    #[doc = " Owned peripheral token. A token can move between threads, but sharing"]
    #[doc = " it would allow concurrent unsynchronized access to the same registers."]
    pub struct Periph<PER: PeripheralSpec> {
        _marker: marker::PhantomData<*mut PER>,
    }
    impl<PER: PeripheralSpec> Periph<PER> {
        #[doc = " Base address of the device, in bytes. The register block descriptor"]
        #[doc = " lives in ordinary Rust memory, not at this address."]
        pub const PTR: *const u8 = PER::ADDRESS as *const u8;
        #[doc = " Returns the device base address without accessing the device."]
        #[inline(always)]
        pub const fn ptr() -> *const u8 {
            Self::PTR
        }
    }
    #[doc = " A register or cluster borrowed from its parent block. The descriptor"]
    #[doc = " holds an address. Dereferencing this view never reads the device."]
    #[repr(transparent)]
    pub struct RegRef<'a, T> {
        inner: T,
        _borrow: marker::PhantomData<&'a T>,
    }
    impl<'a, T> RegRef<'a, T> {
        #[inline(always)]
        pub(crate) const fn new<B>(_: &'a B, inner: T) -> Self {
            Self {
                inner,
                _borrow: marker::PhantomData,
            }
        }
    }
    impl<T> core::ops::Deref for RegRef<'_, T> {
        type Target = T;
        #[inline(always)]
        fn deref(&self) -> &T {
            &self.inner
        }
    }
    #[doc = " A typed register address. The generated accessors keep the borrow of"]
    #[doc = " the owning peripheral alive through the returned [`RegRef`]."]
    #[repr(transparent)]
    pub struct Reg<REG: RegisterSpec> {
        register: RegisterPtr<REG::Ux>,
        _marker: marker::PhantomData<REG>,
    }
    impl<REG: RegisterSpec> Reg<REG> {
        #[doc = " # Safety"]
        #[doc = ""]
        #[doc = " The address must designate the aligned register described by REG."]
        #[doc = " Its width, access permissions and lifetime must match the device."]
        #[inline(always)]
        pub(crate) const unsafe fn from_ptr(ptr: *mut u8) -> Self {
            Self {
                register: RegisterPtr(ptr.cast()),
                _marker: marker::PhantomData,
            }
        }
        #[doc = " Returns the underlying register address without accessing it."]
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut REG::Ux {
            self.register.0
        }
    }
    #[repr(transparent)]
    struct RegisterPtr<T>(*mut T);
    impl<T: Copy> RegisterPtr<T> {
        #[inline(always)]
        fn get(&self) -> T {
            unsafe { self.0.read_volatile() }
        }
        #[inline(always)]
        fn set(&self, value: T) {
            unsafe { self.0.write_volatile(value) }
        }
    }
    impl<REG: Readable> Reg<REG> {
        #[doc = " Reads the contents of a `Readable` register."]
        #[doc = ""]
        #[doc = " You can read the raw contents of a register by using `bits`:"]
        #[doc = " ```ignore"]
        #[doc = " let bits = periph.reg.read().bits();"]
        #[doc = " ```"]
        #[doc = " or get the content of a particular field of a register:"]
        #[doc = " ```ignore"]
        #[doc = " let reader = periph.reg.read();"]
        #[doc = " let bits = reader.field1().bits();"]
        #[doc = " let flag = reader.field2().bit_is_set();"]
        #[doc = " ```"]
        #[inline(always)]
        pub fn read(&self) -> R<REG> {
            R {
                bits: self.register.get(),
                _reg: marker::PhantomData,
            }
        }
    }
    impl<REG: Resettable + Writable> Reg<REG> {
        #[inline(always)]
        #[doc = "Write the reset value."]
        #[doc = ""]
        #[doc = "# Safety"]
        #[doc = ""]
        #[doc = "Exclude conflicting access throughout the operation. Check any read"]
        #[doc = "side effects and the entire value written, including unchanged or"]
        #[doc = "zeroed bits, against the device state. For DMA, keep the full transfer"]
        #[doc = "range valid, aligned, and free of conflicting accesses until the"]
        #[doc = "hardware has stopped accessing it."]
        pub unsafe fn reset(&self) {
            self.register.set(REG::RESET_VALUE)
        }
        #[inline(always)]
        #[doc = "Start from the reset value, write, and return the bits written."]
        #[doc = ""]
        #[doc = "# Safety"]
        #[doc = ""]
        #[doc = "Exclude conflicting access throughout the operation. Check any read"]
        #[doc = "side effects and the entire value written, including unchanged or"]
        #[doc = "zeroed bits, against the device state. For DMA, keep the full transfer"]
        #[doc = "range valid, aligned, and free of conflicting accesses until the"]
        #[doc = "hardware has stopped accessing it."]
        pub unsafe fn write<F>(&self, f: F) -> REG::Ux
        where
            F: FnOnce(&mut W<REG>) -> &mut W<REG>,
        {
            let value = f(&mut W {
                bits: REG::RESET_VALUE & !REG::ONE_TO_MODIFY_FIELDS_BITMAP
                    | REG::ZERO_TO_MODIFY_FIELDS_BITMAP,
                _reg: marker::PhantomData,
            })
            .bits;
            self.register.set(value);
            value
        }
        #[doc = " Prepare bits for delayed write to register."]
        #[inline(always)]
        pub fn prepare<F>(&self, f: F) -> REG::Ux
        where
            F: FnOnce(&mut W<REG>) -> &mut W<REG>,
        {
            f(&mut W {
                bits: REG::RESET_VALUE & !REG::ONE_TO_MODIFY_FIELDS_BITMAP
                    | REG::ZERO_TO_MODIFY_FIELDS_BITMAP,
                _reg: marker::PhantomData,
            })
            .bits
        }
        #[inline(always)]
        #[doc = "Start from the reset value, write, and return the closure result."]
        #[doc = ""]
        #[doc = "# Safety"]
        #[doc = ""]
        #[doc = "Exclude conflicting access throughout the operation. Check any read"]
        #[doc = "side effects and the entire value written, including unchanged or"]
        #[doc = "zeroed bits, against the device state. For DMA, keep the full transfer"]
        #[doc = "range valid, aligned, and free of conflicting accesses until the"]
        #[doc = "hardware has stopped accessing it."]
        pub unsafe fn from_write<F, T>(&self, f: F) -> T
        where
            F: FnOnce(&mut W<REG>) -> T,
        {
            let mut writer = W {
                bits: REG::RESET_VALUE & !REG::ONE_TO_MODIFY_FIELDS_BITMAP
                    | REG::ZERO_TO_MODIFY_FIELDS_BITMAP,
                _reg: marker::PhantomData,
            };
            let result = f(&mut writer);
            self.register.set(writer.bits);
            result
        }
    }
    impl<REG: Writable> Reg<REG> {
        #[inline(always)]
        #[doc = "Start from zero, write, and return the bits written."]
        #[doc = ""]
        #[doc = "# Safety"]
        #[doc = ""]
        #[doc = "Exclude conflicting access throughout the operation. Check any read"]
        #[doc = "side effects and the entire value written, including unchanged or"]
        #[doc = "zeroed bits, against the device state. For DMA, keep the full transfer"]
        #[doc = "range valid, aligned, and free of conflicting accesses until the"]
        #[doc = "hardware has stopped accessing it."]
        pub unsafe fn write_with_zero<F>(&self, f: F) -> REG::Ux
        where
            F: FnOnce(&mut W<REG>) -> &mut W<REG>,
        {
            let value = f(&mut W {
                bits: REG::Ux::ZERO,
                _reg: marker::PhantomData,
            })
            .bits;
            self.register.set(value);
            value
        }
        #[inline(always)]
        #[doc = "Start from zero, write, and return the closure result."]
        #[doc = ""]
        #[doc = "# Safety"]
        #[doc = ""]
        #[doc = "Exclude conflicting access throughout the operation. Check any read"]
        #[doc = "side effects and the entire value written, including unchanged or"]
        #[doc = "zeroed bits, against the device state. For DMA, keep the full transfer"]
        #[doc = "range valid, aligned, and free of conflicting accesses until the"]
        #[doc = "hardware has stopped accessing it."]
        pub unsafe fn from_write_with_zero<F, T>(&self, f: F) -> T
        where
            F: FnOnce(&mut W<REG>) -> T,
        {
            let mut writer = W {
                bits: REG::Ux::ZERO,
                _reg: marker::PhantomData,
            };
            let result = f(&mut writer);
            self.register.set(writer.bits);
            result
        }
    }
    impl<REG: Readable + Writable> Reg<REG> {
        #[inline(always)]
        #[doc = "Read, modify, and write the register. Return the bits written."]
        #[doc = ""]
        #[doc = "# Safety"]
        #[doc = ""]
        #[doc = "Exclude conflicting access throughout the operation. Check any read"]
        #[doc = "side effects and the entire value written, including unchanged or"]
        #[doc = "zeroed bits, against the device state. For DMA, keep the full transfer"]
        #[doc = "range valid, aligned, and free of conflicting accesses until the"]
        #[doc = "hardware has stopped accessing it."]
        pub unsafe fn modify<F>(&self, f: F) -> REG::Ux
        where
            for<'w> F: FnOnce(&R<REG>, &'w mut W<REG>) -> &'w mut W<REG>,
        {
            let bits = self.register.get();
            let value = f(
                &R {
                    bits,
                    _reg: marker::PhantomData,
                },
                &mut W {
                    bits: bits & !REG::ONE_TO_MODIFY_FIELDS_BITMAP
                        | REG::ZERO_TO_MODIFY_FIELDS_BITMAP,
                    _reg: marker::PhantomData,
                },
            )
            .bits;
            self.register.set(value);
            value
        }
        #[inline(always)]
        #[doc = "Read, modify, and write the register. Return the closure result."]
        #[doc = ""]
        #[doc = "# Safety"]
        #[doc = ""]
        #[doc = "Exclude conflicting access throughout the operation. Check any read"]
        #[doc = "side effects and the entire value written, including unchanged or"]
        #[doc = "zeroed bits, against the device state. For DMA, keep the full transfer"]
        #[doc = "range valid, aligned, and free of conflicting accesses until the"]
        #[doc = "hardware has stopped accessing it."]
        pub unsafe fn from_modify<F, T>(&self, f: F) -> T
        where
            for<'w> F: FnOnce(&R<REG>, &'w mut W<REG>) -> T,
        {
            let bits = self.register.get();
            let mut writer = W {
                bits: bits & !REG::ONE_TO_MODIFY_FIELDS_BITMAP | REG::ZERO_TO_MODIFY_FIELDS_BITMAP,
                _reg: marker::PhantomData,
            };
            let result = f(
                &R {
                    bits,
                    _reg: marker::PhantomData,
                },
                &mut writer,
            );
            self.register.set(writer.bits);
            result
        }
    }
    impl<REG: Readable> core::fmt::Debug for crate::generic::Reg<REG>
    where
        R<REG>: core::fmt::Debug,
    {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            core::fmt::Debug::fmt(&self.read(), f)
        }
    }
}
#[doc(hidden)]
pub mod interrupt {
    #[doc = r"Enumeration of all the interrupts."]
    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    #[repr(u16)]
    #[non_exhaustive]
    pub enum Interrupt {
        #[doc = "4 - TIMER0"]
        TIMER0 = 4,
        #[doc = "5 - TIMER1"]
        TIMER1 = 5,
        #[doc = "6 - TIMER2"]
        TIMER2 = 6,
        #[doc = "7 - TIMER3"]
        TIMER3 = 7,
        #[doc = "11 - ALNK"]
        ALNK = 11,
        #[doc = "15 - SPI0"]
        SPI0 = 15,
        #[doc = "16 - SPI1"]
        SPI1 = 16,
        #[doc = "19 - UART0"]
        UART0 = 19,
        #[doc = "20 - UART1"]
        UART1 = 20,
        #[doc = "21 - UART2"]
        UART2 = 21,
        #[doc = "25 - SPI3"]
        SPI3 = 25,
        #[doc = "29 - BLE_RX"]
        BLE_RX = 29,
        #[doc = "37 - SPI2"]
        SPI2 = 37,
        #[doc = "45 - BLE_EVENT"]
        BLE_EVENT = 45,
        #[doc = "48 - DMA_COPY"]
        DMA_COPY = 48,
        #[doc = "62 - TIMER4"]
        TIMER4 = 62,
        #[doc = "63 - TIMER5"]
        TIMER5 = 63,
    }
    #[doc = r" TryFromInterruptError"]
    #[derive(Debug, Copy, Clone)]
    pub struct TryFromInterruptError(());
    impl Interrupt {
        #[doc = r" Attempt to convert a given value into an `Interrupt`"]
        #[inline]
        pub fn try_from(value: u8) -> Result<Self, TryFromInterruptError> {
            match value {
                4 => Ok(Interrupt::TIMER0),
                5 => Ok(Interrupt::TIMER1),
                6 => Ok(Interrupt::TIMER2),
                7 => Ok(Interrupt::TIMER3),
                11 => Ok(Interrupt::ALNK),
                15 => Ok(Interrupt::SPI0),
                16 => Ok(Interrupt::SPI1),
                19 => Ok(Interrupt::UART0),
                20 => Ok(Interrupt::UART1),
                21 => Ok(Interrupt::UART2),
                25 => Ok(Interrupt::SPI3),
                29 => Ok(Interrupt::BLE_RX),
                37 => Ok(Interrupt::SPI2),
                45 => Ok(Interrupt::BLE_EVENT),
                48 => Ok(Interrupt::DMA_COPY),
                62 => Ok(Interrupt::TIMER4),
                63 => Ok(Interrupt::TIMER5),
                _ => Err(TryFromInterruptError(())),
            }
        }
    }
}
pub use self::interrupt::Interrupt;
impl core::ops::Deref for Baseband {
    type Target = baseband::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: baseband::RegisterBlock =
            unsafe { baseband::RegisterBlock::from_ptr(Baseband::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "Bluetooth LE baseband"]
pub type Baseband = crate::Periph<BasebandSpec>;
pub struct BasebandSpec;
impl crate::PeripheralSpec for BasebandSpec {
    type RB = baseband::RegisterBlock;
    const ADDRESS: usize = 0x0002_8000;
    const NAME: &'static str = "Baseband";
}
#[doc = "Bluetooth LE baseband"]
pub mod baseband {
    #[doc = "Register block"]
    #[repr(transparent)]
    #[derive(Debug)]
    pub struct RegisterBlock {
        ptr: *mut u8,
    }
    impl RegisterBlock {
        #[doc = r" # Safety"]
        #[doc = r""]
        #[doc = r" The caller must own the described registers and ensure that"]
        #[doc = r" their addresses, alignment and access modes match the SVD"]
        #[doc = r" for the lifetime of this block and its borrowed views."]
        #[inline(always)]
        pub(crate) const unsafe fn from_ptr(ptr: *mut u8) -> Self {
            Self { ptr }
        }
        #[doc = "0x00 - Baseband control"]
        #[inline(always)]
        pub const fn con(&self) -> crate::generic::RegRef<'_, Con> {
            let ptr = self.ptr.wrapping_add(0);
            crate::generic::RegRef::new(self, unsafe { Con::from_ptr(ptr) })
        }
        #[doc = "0x08 - Configuration word at offset 0x08"]
        #[inline(always)]
        pub const fn t08(&self) -> crate::generic::RegRef<'_, T08> {
            let ptr = self.ptr.wrapping_add(8);
            crate::generic::RegRef::new(self, unsafe { T08::from_ptr(ptr) })
        }
        #[doc = "0x0c - Configuration word at offset 0x0c"]
        #[inline(always)]
        pub const fn t0c(&self) -> crate::generic::RegRef<'_, T0c> {
            let ptr = self.ptr.wrapping_add(12);
            crate::generic::RegRef::new(self, unsafe { T0c::from_ptr(ptr) })
        }
        #[doc = "0x10 - Configuration word at offset 0x10"]
        #[inline(always)]
        pub const fn t10(&self) -> crate::generic::RegRef<'_, T10> {
            let ptr = self.ptr.wrapping_add(16);
            crate::generic::RegRef::new(self, unsafe { T10::from_ptr(ptr) })
        }
        #[doc = "0x14 - Configuration word at offset 0x14"]
        #[inline(always)]
        pub const fn t14(&self) -> crate::generic::RegRef<'_, T14> {
            let ptr = self.ptr.wrapping_add(20);
            crate::generic::RegRef::new(self, unsafe { T14::from_ptr(ptr) })
        }
        #[doc = "0x18 - Configuration word at offset 0x18"]
        #[inline(always)]
        pub const fn t18(&self) -> crate::generic::RegRef<'_, T18> {
            let ptr = self.ptr.wrapping_add(24);
            crate::generic::RegRef::new(self, unsafe { T18::from_ptr(ptr) })
        }
        #[doc = "0x1c - Issue a command for one link table column (column index starts at bit 10)"]
        #[inline(always)]
        pub const fn colcmd(&self) -> crate::generic::RegRef<'_, Colcmd> {
            let ptr = self.ptr.wrapping_add(28);
            crate::generic::RegRef::new(self, unsafe { Colcmd::from_ptr(ptr) })
        }
        #[doc = "0x20 - Column write data"]
        #[inline(always)]
        pub const fn coldata(&self) -> crate::generic::RegRef<'_, Coldata> {
            let ptr = self.ptr.wrapping_add(32);
            crate::generic::RegRef::new(self, unsafe { Coldata::from_ptr(ptr) })
        }
        #[doc = "0x24 - Column read result"]
        #[inline(always)]
        pub const fn colres(&self) -> crate::generic::RegRef<'_, Colres> {
            let ptr = self.ptr.wrapping_add(36);
            crate::generic::RegRef::new(self, unsafe { Colres::from_ptr(ptr) })
        }
        #[doc = "0x28 - Enable event interrupts at bit n and receive interrupts at bit 8+n for link n"]
        #[inline(always)]
        pub const fn ien(&self) -> crate::generic::RegRef<'_, Ien> {
            let ptr = self.ptr.wrapping_add(40);
            crate::generic::RegRef::new(self, unsafe { Ien::from_ptr(ptr) })
        }
        #[doc = "0x2c - Write one to acknowledge an event at bit n or reception at bit 8+n for link n"]
        #[inline(always)]
        pub const fn iack(&self) -> crate::generic::RegRef<'_, Iack> {
            let ptr = self.ptr.wrapping_add(44);
            crate::generic::RegRef::new(self, unsafe { Iack::from_ptr(ptr) })
        }
        #[doc = "0x30 - Pending interrupts in the same positions as IEN"]
        #[inline(always)]
        pub const fn ipnd(&self) -> crate::generic::RegRef<'_, Ipnd> {
            let ptr = self.ptr.wrapping_add(48);
            crate::generic::RegRef::new(self, unsafe { Ipnd::from_ptr(ptr) })
        }
        #[doc = "0x34 - Configuration word at offset 0x34"]
        #[inline(always)]
        pub const fn t34(&self) -> crate::generic::RegRef<'_, T34> {
            let ptr = self.ptr.wrapping_add(52);
            crate::generic::RegRef::new(self, unsafe { T34::from_ptr(ptr) })
        }
        #[doc = "0x38 - Baseband status and event control"]
        #[inline(always)]
        pub const fn stat(&self) -> crate::generic::RegRef<'_, Stat> {
            let ptr = self.ptr.wrapping_add(56);
            crate::generic::RegRef::new(self, unsafe { Stat::from_ptr(ptr) })
        }
        #[doc = "0x4c - Second interrupt group for link n. Bit n enables and bit 8+n acknowledges"]
        #[inline(always)]
        pub const fn g2en(&self) -> crate::generic::RegRef<'_, G2en> {
            let ptr = self.ptr.wrapping_add(76);
            crate::generic::RegRef::new(self, unsafe { G2en::from_ptr(ptr) })
        }
        #[doc = "0x50 - Second pending interrupt mask"]
        #[inline(always)]
        pub const fn g2pnd(&self) -> crate::generic::RegRef<'_, G2pnd> {
            let ptr = self.ptr.wrapping_add(80);
            crate::generic::RegRef::new(self, unsafe { G2pnd::from_ptr(ptr) })
        }
    }
    #[doc = "CON (rw) register accessor: Baseband control\n\nYou can [`read`](crate::Reg::read) this register and get [`con::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@con`] module"]
    #[doc(alias = "CON")]
    pub type Con = crate::Reg<con::ConSpec>;
    #[doc = "Baseband control"]
    pub mod con {
        #[doc = "Register `CON` reader"]
        pub type R = crate::R<ConSpec>;
        #[doc = "Register `CON` writer"]
        pub type W = crate::W<ConSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Baseband control\n\nYou can [`read`](crate::Reg::read) this register and get [`con::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct ConSpec;
        impl crate::RegisterSpec for ConSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`con::R`](R) reader structure"]
        impl crate::Readable for ConSpec {}
        #[doc = "`write(|w| ..)` method takes [`con::W`](W) writer structure"]
        impl crate::Writable for ConSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "T08 (rw) register accessor: Configuration word at offset 0x08\n\nYou can [`read`](crate::Reg::read) this register and get [`t08::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`t08::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@t08`] module"]
    pub type T08 = crate::Reg<t08::T08Spec>;
    #[doc = "Configuration word at offset 0x08"]
    pub mod t08 {
        #[doc = "Register `T08` reader"]
        pub type R = crate::R<T08Spec>;
        #[doc = "Register `T08` writer"]
        pub type W = crate::W<T08Spec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Configuration word at offset 0x08\n\nYou can [`read`](crate::Reg::read) this register and get [`t08::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`t08::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct T08Spec;
        impl crate::RegisterSpec for T08Spec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`t08::R`](R) reader structure"]
        impl crate::Readable for T08Spec {}
        #[doc = "`write(|w| ..)` method takes [`t08::W`](W) writer structure"]
        impl crate::Writable for T08Spec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "T0C (w) register accessor: Configuration word at offset 0x0c\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`t0c::W`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@t0c`] module"]
    #[doc(alias = "T0C")]
    pub type T0c = crate::Reg<t0c::T0cSpec>;
    #[doc = "Configuration word at offset 0x0c"]
    pub mod t0c {
        #[doc = "Register `T0C` writer"]
        pub type W = crate::W<T0cSpec>;
        impl core::fmt::Debug for crate::generic::Reg<T0cSpec> {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "(not readable)")
            }
        }
        impl W {}
        #[doc = "Configuration word at offset 0x0c\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`t0c::W`](W). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct T0cSpec;
        impl crate::RegisterSpec for T0cSpec {
            type Ux = u32;
        }
        #[doc = "`write(|w| ..)` method takes [`t0c::W`](W) writer structure"]
        impl crate::Writable for T0cSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "T10 (w) register accessor: Configuration word at offset 0x10\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`t10::W`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@t10`] module"]
    pub type T10 = crate::Reg<t10::T10Spec>;
    #[doc = "Configuration word at offset 0x10"]
    pub mod t10 {
        #[doc = "Register `T10` writer"]
        pub type W = crate::W<T10Spec>;
        impl core::fmt::Debug for crate::generic::Reg<T10Spec> {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "(not readable)")
            }
        }
        impl W {}
        #[doc = "Configuration word at offset 0x10\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`t10::W`](W). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct T10Spec;
        impl crate::RegisterSpec for T10Spec {
            type Ux = u32;
        }
        #[doc = "`write(|w| ..)` method takes [`t10::W`](W) writer structure"]
        impl crate::Writable for T10Spec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "T14 (w) register accessor: Configuration word at offset 0x14\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`t14::W`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@t14`] module"]
    pub type T14 = crate::Reg<t14::T14Spec>;
    #[doc = "Configuration word at offset 0x14"]
    pub mod t14 {
        #[doc = "Register `T14` writer"]
        pub type W = crate::W<T14Spec>;
        impl core::fmt::Debug for crate::generic::Reg<T14Spec> {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "(not readable)")
            }
        }
        impl W {}
        #[doc = "Configuration word at offset 0x14\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`t14::W`](W). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct T14Spec;
        impl crate::RegisterSpec for T14Spec {
            type Ux = u32;
        }
        #[doc = "`write(|w| ..)` method takes [`t14::W`](W) writer structure"]
        impl crate::Writable for T14Spec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "T18 (w) register accessor: Configuration word at offset 0x18\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`t18::W`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@t18`] module"]
    pub type T18 = crate::Reg<t18::T18Spec>;
    #[doc = "Configuration word at offset 0x18"]
    pub mod t18 {
        #[doc = "Register `T18` writer"]
        pub type W = crate::W<T18Spec>;
        impl core::fmt::Debug for crate::generic::Reg<T18Spec> {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "(not readable)")
            }
        }
        impl W {}
        #[doc = "Configuration word at offset 0x18\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`t18::W`](W). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct T18Spec;
        impl crate::RegisterSpec for T18Spec {
            type Ux = u32;
        }
        #[doc = "`write(|w| ..)` method takes [`t18::W`](W) writer structure"]
        impl crate::Writable for T18Spec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "COLCMD (w) register accessor: Issue a command for one link table column (column index starts at bit 10)\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`colcmd::W`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@colcmd`] module"]
    #[doc(alias = "COLCMD")]
    pub type Colcmd = crate::Reg<colcmd::ColcmdSpec>;
    #[doc = "Issue a command for one link table column (column index starts at bit 10)"]
    pub mod colcmd {
        #[doc = "Register `COLCMD` writer"]
        pub type W = crate::W<ColcmdSpec>;
        #[doc = "Field `OP` writer - Operation (2 for read, 5 for write)"]
        pub type OpW<'a, REG> = crate::FieldWriter<'a, REG, 4>;
        #[doc = "Field `LINK` writer - Link index below the column selector"]
        pub type LinkW<'a, REG> = crate::FieldWriter<'a, REG, 6>;
        impl W {
            #[doc = "Bits 0:3 - Operation (2 for read, 5 for write)"]
            #[inline(always)]
            pub fn op(&mut self) -> OpW<'_, ColcmdSpec> {
                OpW::new(self, 0)
            }
            #[doc = "Bits 4:9 - Link index below the column selector"]
            #[inline(always)]
            pub fn link(&mut self) -> LinkW<'_, ColcmdSpec> {
                LinkW::new(self, 4)
            }
        }
        #[doc = "Issue a command for one link table column (column index starts at bit 10)\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`colcmd::W`](W). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct ColcmdSpec;
        impl crate::RegisterSpec for ColcmdSpec {
            type Ux = u32;
        }
        #[doc = "`write(|w| ..)` method takes [`colcmd::W`](W) writer structure"]
        impl crate::Writable for ColcmdSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "COLDATA (w) register accessor: Column write data\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`coldata::W`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@coldata`] module"]
    #[doc(alias = "COLDATA")]
    pub type Coldata = crate::Reg<coldata::ColdataSpec>;
    #[doc = "Column write data"]
    pub mod coldata {
        #[doc = "Register `COLDATA` writer"]
        pub type W = crate::W<ColdataSpec>;
        #[doc = "Field `DATA` writer - Low halfword sent before a write command"]
        pub type DataW<'a, REG> = crate::FieldWriter<'a, REG, 16, u16>;
        impl W {
            #[doc = "Bits 0:15 - Low halfword sent before a write command"]
            #[inline(always)]
            pub fn data(&mut self) -> DataW<'_, ColdataSpec> {
                DataW::new(self, 0)
            }
        }
        #[doc = "Column write data\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`coldata::W`](W). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct ColdataSpec;
        impl crate::RegisterSpec for ColdataSpec {
            type Ux = u32;
        }
        #[doc = "`write(|w| ..)` method takes [`coldata::W`](W) writer structure"]
        impl crate::Writable for ColdataSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "COLRES (r) register accessor: Column read result\n\nYou can [`read`](crate::Reg::read) this register and get [`colres::R`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@colres`] module"]
    #[doc(alias = "COLRES")]
    pub type Colres = crate::Reg<colres::ColresSpec>;
    #[doc = "Column read result"]
    pub mod colres {
        #[doc = "Register `COLRES` reader"]
        pub type R = crate::R<ColresSpec>;
        #[doc = "Field `DATA` reader - Low halfword returned after a read command"]
        pub type DataR = crate::FieldReader<u16>;
        impl R {
            #[doc = "Bits 0:15 - Low halfword returned after a read command"]
            #[inline(always)]
            pub fn data(&self) -> DataR {
                DataR::new((self.bits & 0xffff) as u16)
            }
        }
        #[doc = "Column read result\n\nYou can [`read`](crate::Reg::read) this register and get [`colres::R`](R). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct ColresSpec;
        impl crate::RegisterSpec for ColresSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`colres::R`](R) reader structure"]
        impl crate::Readable for ColresSpec {}
    }
    #[doc = "IEN (rw) register accessor: Enable event interrupts at bit n and receive interrupts at bit 8+n for link n\n\nYou can [`read`](crate::Reg::read) this register and get [`ien::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`ien::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@ien`] module"]
    #[doc(alias = "IEN")]
    pub type Ien = crate::Reg<ien::IenSpec>;
    #[doc = "Enable event interrupts at bit n and receive interrupts at bit 8+n for link n"]
    pub mod ien {
        #[doc = "Register `IEN` reader"]
        pub type R = crate::R<IenSpec>;
        #[doc = "Register `IEN` writer"]
        pub type W = crate::W<IenSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Enable event interrupts at bit n and receive interrupts at bit 8+n for link n\n\nYou can [`read`](crate::Reg::read) this register and get [`ien::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`ien::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct IenSpec;
        impl crate::RegisterSpec for IenSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`ien::R`](R) reader structure"]
        impl crate::Readable for IenSpec {}
        #[doc = "`write(|w| ..)` method takes [`ien::W`](W) writer structure"]
        impl crate::Writable for IenSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "IACK (w) register accessor: Write one to acknowledge an event at bit n or reception at bit 8+n for link n\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`iack::W`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@iack`] module"]
    #[doc(alias = "IACK")]
    pub type Iack = crate::Reg<iack::IackSpec>;
    #[doc = "Write one to acknowledge an event at bit n or reception at bit 8+n for link n"]
    pub mod iack {
        #[doc = "Register `IACK` writer"]
        pub type W = crate::W<IackSpec>;
        impl core::fmt::Debug for crate::generic::Reg<IackSpec> {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "(not readable)")
            }
        }
        impl W {}
        #[doc = "Write one to acknowledge an event at bit n or reception at bit 8+n for link n\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`iack::W`](W). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct IackSpec;
        impl crate::RegisterSpec for IackSpec {
            type Ux = u32;
        }
        #[doc = "`write(|w| ..)` method takes [`iack::W`](W) writer structure"]
        impl crate::Writable for IackSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "IPND (r) register accessor: Pending interrupts in the same positions as IEN\n\nYou can [`read`](crate::Reg::read) this register and get [`ipnd::R`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@ipnd`] module"]
    #[doc(alias = "IPND")]
    pub type Ipnd = crate::Reg<ipnd::IpndSpec>;
    #[doc = "Pending interrupts in the same positions as IEN"]
    pub mod ipnd {
        #[doc = "Register `IPND` reader"]
        pub type R = crate::R<IpndSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        #[doc = "Pending interrupts in the same positions as IEN\n\nYou can [`read`](crate::Reg::read) this register and get [`ipnd::R`](R). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct IpndSpec;
        impl crate::RegisterSpec for IpndSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`ipnd::R`](R) reader structure"]
        impl crate::Readable for IpndSpec {}
    }
    #[doc = "T34 (w) register accessor: Configuration word at offset 0x34\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`t34::W`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@t34`] module"]
    pub type T34 = crate::Reg<t34::T34Spec>;
    #[doc = "Configuration word at offset 0x34"]
    pub mod t34 {
        #[doc = "Register `T34` writer"]
        pub type W = crate::W<T34Spec>;
        impl core::fmt::Debug for crate::generic::Reg<T34Spec> {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "(not readable)")
            }
        }
        impl W {}
        #[doc = "Configuration word at offset 0x34\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`t34::W`](W). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct T34Spec;
        impl crate::RegisterSpec for T34Spec {
            type Ux = u32;
        }
        #[doc = "`write(|w| ..)` method takes [`t34::W`](W) writer structure"]
        impl crate::Writable for T34Spec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "STAT (rw) register accessor: Baseband status and event control\n\nYou can [`read`](crate::Reg::read) this register and get [`stat::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`stat::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@stat`] module"]
    #[doc(alias = "STAT")]
    pub type Stat = crate::Reg<stat::StatSpec>;
    #[doc = "Baseband status and event control"]
    pub mod stat {
        #[doc = "Register `STAT` reader"]
        pub type R = crate::R<StatSpec>;
        #[doc = "Register `STAT` writer"]
        pub type W = crate::W<StatSpec>;
        #[doc = "Field `BUSY` reader - Polled until clear while stopping a link"]
        pub type BusyR = crate::BitReader;
        #[doc = "Field `FLAG` reader - Global event flag acknowledged by writing bit 6"]
        pub type FlagR = crate::BitReader;
        impl R {
            #[doc = "Bit 1 - Polled until clear while stopping a link"]
            #[inline(always)]
            pub fn busy(&self) -> BusyR {
                BusyR::new(((self.bits >> 1) & 1) != 0)
            }
            #[doc = "Bit 7 - Global event flag acknowledged by writing bit 6"]
            #[inline(always)]
            pub fn flag(&self) -> FlagR {
                FlagR::new(((self.bits >> 7) & 1) != 0)
            }
        }
        impl W {}
        #[doc = "Baseband status and event control\n\nYou can [`read`](crate::Reg::read) this register and get [`stat::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`stat::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct StatSpec;
        impl crate::RegisterSpec for StatSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`stat::R`](R) reader structure"]
        impl crate::Readable for StatSpec {}
        #[doc = "`write(|w| ..)` method takes [`stat::W`](W) writer structure"]
        impl crate::Writable for StatSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "G2EN (rw) register accessor: Second interrupt group for link n. Bit n enables and bit 8+n acknowledges\n\nYou can [`read`](crate::Reg::read) this register and get [`g2en::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`g2en::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@g2en`] module"]
    #[doc(alias = "G2EN")]
    pub type G2en = crate::Reg<g2en::G2enSpec>;
    #[doc = "Second interrupt group for link n. Bit n enables and bit 8+n acknowledges"]
    pub mod g2en {
        #[doc = "Register `G2EN` reader"]
        pub type R = crate::R<G2enSpec>;
        #[doc = "Register `G2EN` writer"]
        pub type W = crate::W<G2enSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Second interrupt group for link n. Bit n enables and bit 8+n acknowledges\n\nYou can [`read`](crate::Reg::read) this register and get [`g2en::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`g2en::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct G2enSpec;
        impl crate::RegisterSpec for G2enSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`g2en::R`](R) reader structure"]
        impl crate::Readable for G2enSpec {}
        #[doc = "`write(|w| ..)` method takes [`g2en::W`](W) writer structure"]
        impl crate::Writable for G2enSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "G2PND (r) register accessor: Second pending interrupt mask\n\nYou can [`read`](crate::Reg::read) this register and get [`g2pnd::R`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@g2pnd`] module"]
    #[doc(alias = "G2PND")]
    pub type G2pnd = crate::Reg<g2pnd::G2pndSpec>;
    #[doc = "Second pending interrupt mask"]
    pub mod g2pnd {
        #[doc = "Register `G2PND` reader"]
        pub type R = crate::R<G2pndSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        #[doc = "Second pending interrupt mask\n\nYou can [`read`](crate::Reg::read) this register and get [`g2pnd::R`](R). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct G2pndSpec;
        impl crate::RegisterSpec for G2pndSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`g2pnd::R`](R) reader structure"]
        impl crate::Readable for G2pndSpec {}
    }
}
impl core::ops::Deref for Rng {
    type Target = rng::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: rng::RegisterBlock =
            unsafe { rng::RegisterBlock::from_ptr(Rng::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "Random number source"]
pub type Rng = crate::Periph<RngSpec>;
pub struct RngSpec;
impl crate::PeripheralSpec for RngSpec {
    type RB = rng::RegisterBlock;
    const ADDRESS: usize = 0x0001_3b00;
    const NAME: &'static str = "Rng";
}
#[doc = "Random number source"]
pub mod rng {
    #[doc = "Register block"]
    #[repr(transparent)]
    #[derive(Debug)]
    pub struct RegisterBlock {
        ptr: *mut u8,
    }
    impl RegisterBlock {
        #[doc = r" # Safety"]
        #[doc = r""]
        #[doc = r" The caller must own the described registers and ensure that"]
        #[doc = r" their addresses, alignment and access modes match the SVD"]
        #[doc = r" for the lifetime of this block and its borrowed views."]
        #[inline(always)]
        pub(crate) const unsafe fn from_ptr(ptr: *mut u8) -> Self {
            Self { ptr }
        }
        #[doc = "0x00 - First random word"]
        #[inline(always)]
        pub const fn word0(&self) -> crate::generic::RegRef<'_, Word0> {
            let ptr = self.ptr.wrapping_add(0);
            crate::generic::RegRef::new(self, unsafe { Word0::from_ptr(ptr) })
        }
        #[doc = "0x04 - Second random word"]
        #[inline(always)]
        pub const fn word1(&self) -> crate::generic::RegRef<'_, Word1> {
            let ptr = self.ptr.wrapping_add(4);
            crate::generic::RegRef::new(self, unsafe { Word1::from_ptr(ptr) })
        }
    }
    #[doc = "WORD0 (r) register accessor: First random word\n\nYou can [`read`](crate::Reg::read) this register and get [`word0::R`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@word0`] module"]
    #[doc(alias = "WORD0")]
    pub type Word0 = crate::Reg<word0::Word0Spec>;
    #[doc = "First random word"]
    pub mod word0 {
        #[doc = "Register `WORD0` reader"]
        pub type R = crate::R<Word0Spec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        #[doc = "First random word\n\nYou can [`read`](crate::Reg::read) this register and get [`word0::R`](R). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct Word0Spec;
        impl crate::RegisterSpec for Word0Spec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`word0::R`](R) reader structure"]
        impl crate::Readable for Word0Spec {}
    }
    #[doc = "WORD1 (r) register accessor: Second random word\n\nYou can [`read`](crate::Reg::read) this register and get [`word1::R`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@word1`] module"]
    #[doc(alias = "WORD1")]
    pub type Word1 = crate::Reg<word1::Word1Spec>;
    #[doc = "Second random word"]
    pub mod word1 {
        #[doc = "Register `WORD1` reader"]
        pub type R = crate::R<Word1Spec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        #[doc = "Second random word\n\nYou can [`read`](crate::Reg::read) this register and get [`word1::R`](R). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct Word1Spec;
        impl crate::RegisterSpec for Word1Spec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`word1::R`](R) reader structure"]
        impl crate::Readable for Word1Spec {}
    }
}
impl core::ops::Deref for Clock {
    type Target = clock::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: clock::RegisterBlock =
            unsafe { clock::RegisterBlock::from_ptr(Clock::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "Power and clock selection"]
pub type Clock = crate::Periph<ClockSpec>;
pub struct ClockSpec;
impl crate::PeripheralSpec for ClockSpec {
    type RB = clock::RegisterBlock;
    const ADDRESS: usize = 0x0001_0000;
    const NAME: &'static str = "Clock";
}
#[doc = "Power and clock selection"]
pub mod clock {
    #[doc = "Register block"]
    #[repr(transparent)]
    #[derive(Debug)]
    pub struct RegisterBlock {
        ptr: *mut u8,
    }
    impl RegisterBlock {
        #[doc = r" # Safety"]
        #[doc = r""]
        #[doc = r" The caller must own the described registers and ensure that"]
        #[doc = r" their addresses, alignment and access modes match the SVD"]
        #[doc = r" for the lifetime of this block and its borrowed views."]
        #[inline(always)]
        pub(crate) const unsafe fn from_ptr(ptr: *mut u8) -> Self {
            Self { ptr }
        }
        #[doc = "0x00 - Power control (also known as JL_POWER.CON)"]
        #[inline(always)]
        pub const fn pwr_con(&self) -> crate::generic::RegRef<'_, PwrCon> {
            let ptr = self.ptr.wrapping_add(0);
            crate::generic::RegRef::new(self, unsafe { PwrCon::from_ptr(ptr) })
        }
        #[doc = "0x08 - System clock divider"]
        #[inline(always)]
        pub const fn sys_div(&self) -> crate::generic::RegRef<'_, SysDiv> {
            let ptr = self.ptr.wrapping_add(8);
            crate::generic::RegRef::new(self, unsafe { SysDiv::from_ptr(ptr) })
        }
        #[doc = "0x0c - Clock control 0"]
        #[inline(always)]
        pub const fn clk_con0(&self) -> crate::generic::RegRef<'_, ClkCon0> {
            let ptr = self.ptr.wrapping_add(12);
            crate::generic::RegRef::new(self, unsafe { ClkCon0::from_ptr(ptr) })
        }
        #[doc = "0x10 - Peripheral clock selection"]
        #[inline(always)]
        pub const fn clk_con1(&self) -> crate::generic::RegRef<'_, ClkCon1> {
            let ptr = self.ptr.wrapping_add(16);
            crate::generic::RegRef::new(self, unsafe { ClkCon1::from_ptr(ptr) })
        }
        #[doc = "0x14 - Clock control 2"]
        #[inline(always)]
        pub const fn clk_con2(&self) -> crate::generic::RegRef<'_, ClkCon2> {
            let ptr = self.ptr.wrapping_add(20);
            crate::generic::RegRef::new(self, unsafe { ClkCon2::from_ptr(ptr) })
        }
        #[doc = "0x18 - Clock control 3"]
        #[inline(always)]
        pub const fn clk_con3(&self) -> crate::generic::RegRef<'_, ClkCon3> {
            let ptr = self.ptr.wrapping_add(24);
            crate::generic::RegRef::new(self, unsafe { ClkCon3::from_ptr(ptr) })
        }
    }
    #[doc = "PWR_CON (rw) register accessor: Power control (also known as JL_POWER.CON)\n\nYou can [`read`](crate::Reg::read) this register and get [`pwr_con::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`pwr_con::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@pwr_con`] module"]
    #[doc(alias = "PWR_CON")]
    pub type PwrCon = crate::Reg<pwr_con::PwrConSpec>;
    #[doc = "Power control (also known as JL_POWER.CON)"]
    pub mod pwr_con {
        #[doc = "Register `PWR_CON` reader"]
        pub type R = crate::R<PwrConSpec>;
        #[doc = "Register `PWR_CON` writer"]
        pub type W = crate::W<PwrConSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Power control (also known as JL_POWER.CON)\n\nYou can [`read`](crate::Reg::read) this register and get [`pwr_con::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`pwr_con::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct PwrConSpec;
        impl crate::RegisterSpec for PwrConSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`pwr_con::R`](R) reader structure"]
        impl crate::Readable for PwrConSpec {}
        #[doc = "`write(|w| ..)` method takes [`pwr_con::W`](W) writer structure"]
        impl crate::Writable for PwrConSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "SYS_DIV (rw) register accessor: System clock divider\n\nYou can [`read`](crate::Reg::read) this register and get [`sys_div::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`sys_div::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@sys_div`] module"]
    #[doc(alias = "SYS_DIV")]
    pub type SysDiv = crate::Reg<sys_div::SysDivSpec>;
    #[doc = "System clock divider"]
    pub mod sys_div {
        #[doc = "Register `SYS_DIV` reader"]
        pub type R = crate::R<SysDivSpec>;
        #[doc = "Register `SYS_DIV` writer"]
        pub type W = crate::W<SysDivSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "System clock divider\n\nYou can [`read`](crate::Reg::read) this register and get [`sys_div::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`sys_div::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct SysDivSpec;
        impl crate::RegisterSpec for SysDivSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`sys_div::R`](R) reader structure"]
        impl crate::Readable for SysDivSpec {}
        #[doc = "`write(|w| ..)` method takes [`sys_div::W`](W) writer structure"]
        impl crate::Writable for SysDivSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "CLK_CON0 (rw) register accessor: Clock control 0\n\nYou can [`read`](crate::Reg::read) this register and get [`clk_con0::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`clk_con0::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@clk_con0`] module"]
    #[doc(alias = "CLK_CON0")]
    pub type ClkCon0 = crate::Reg<clk_con0::ClkCon0Spec>;
    #[doc = "Clock control 0"]
    pub mod clk_con0 {
        #[doc = "Register `CLK_CON0` reader"]
        pub type R = crate::R<ClkCon0Spec>;
        #[doc = "Register `CLK_CON0` writer"]
        pub type W = crate::W<ClkCon0Spec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Clock control 0\n\nYou can [`read`](crate::Reg::read) this register and get [`clk_con0::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`clk_con0::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct ClkCon0Spec;
        impl crate::RegisterSpec for ClkCon0Spec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`clk_con0::R`](R) reader structure"]
        impl crate::Readable for ClkCon0Spec {}
        #[doc = "`write(|w| ..)` method takes [`clk_con0::W`](W) writer structure"]
        impl crate::Writable for ClkCon0Spec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "CLK_CON1 (rw) register accessor: Peripheral clock selection\n\nYou can [`read`](crate::Reg::read) this register and get [`clk_con1::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`clk_con1::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@clk_con1`] module"]
    #[doc(alias = "CLK_CON1")]
    pub type ClkCon1 = crate::Reg<clk_con1::ClkCon1Spec>;
    #[doc = "Peripheral clock selection"]
    pub mod clk_con1 {
        #[doc = "Register `CLK_CON1` reader"]
        pub type R = crate::R<ClkCon1Spec>;
        #[doc = "Register `CLK_CON1` writer"]
        pub type W = crate::W<ClkCon1Spec>;
        #[doc = "Field `UART_CLK` reader - UART clock source (1 selects the 48 MHz PLL)"]
        pub type UartClkR = crate::FieldReader;
        #[doc = "Field `UART_CLK` writer - UART clock source (1 selects the 48 MHz PLL)"]
        pub type UartClkW<'a, REG> = crate::FieldWriter<'a, REG, 2>;
        impl R {
            #[doc = "Bits 10:11 - UART clock source (1 selects the 48 MHz PLL)"]
            #[inline(always)]
            pub fn uart_clk(&self) -> UartClkR {
                UartClkR::new(((self.bits >> 10) & 3) as u8)
            }
        }
        impl W {
            #[doc = "Bits 10:11 - UART clock source (1 selects the 48 MHz PLL)"]
            #[inline(always)]
            pub fn uart_clk(&mut self) -> UartClkW<'_, ClkCon1Spec> {
                UartClkW::new(self, 10)
            }
        }
        #[doc = "Peripheral clock selection\n\nYou can [`read`](crate::Reg::read) this register and get [`clk_con1::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`clk_con1::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct ClkCon1Spec;
        impl crate::RegisterSpec for ClkCon1Spec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`clk_con1::R`](R) reader structure"]
        impl crate::Readable for ClkCon1Spec {}
        #[doc = "`write(|w| ..)` method takes [`clk_con1::W`](W) writer structure"]
        impl crate::Writable for ClkCon1Spec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "CLK_CON2 (rw) register accessor: Clock control 2\n\nYou can [`read`](crate::Reg::read) this register and get [`clk_con2::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`clk_con2::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@clk_con2`] module"]
    #[doc(alias = "CLK_CON2")]
    pub type ClkCon2 = crate::Reg<clk_con2::ClkCon2Spec>;
    #[doc = "Clock control 2"]
    pub mod clk_con2 {
        #[doc = "Register `CLK_CON2` reader"]
        pub type R = crate::R<ClkCon2Spec>;
        #[doc = "Register `CLK_CON2` writer"]
        pub type W = crate::W<ClkCon2Spec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Clock control 2\n\nYou can [`read`](crate::Reg::read) this register and get [`clk_con2::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`clk_con2::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct ClkCon2Spec;
        impl crate::RegisterSpec for ClkCon2Spec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`clk_con2::R`](R) reader structure"]
        impl crate::Readable for ClkCon2Spec {}
        #[doc = "`write(|w| ..)` method takes [`clk_con2::W`](W) writer structure"]
        impl crate::Writable for ClkCon2Spec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "CLK_CON3 (rw) register accessor: Clock control 3\n\nYou can [`read`](crate::Reg::read) this register and get [`clk_con3::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`clk_con3::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@clk_con3`] module"]
    #[doc(alias = "CLK_CON3")]
    pub type ClkCon3 = crate::Reg<clk_con3::ClkCon3Spec>;
    #[doc = "Clock control 3"]
    pub mod clk_con3 {
        #[doc = "Register `CLK_CON3` reader"]
        pub type R = crate::R<ClkCon3Spec>;
        #[doc = "Register `CLK_CON3` writer"]
        pub type W = crate::W<ClkCon3Spec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Clock control 3\n\nYou can [`read`](crate::Reg::read) this register and get [`clk_con3::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`clk_con3::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct ClkCon3Spec;
        impl crate::RegisterSpec for ClkCon3Spec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`clk_con3::R`](R) reader structure"]
        impl crate::Readable for ClkCon3Spec {}
        #[doc = "`write(|w| ..)` method takes [`clk_con3::W`](W) writer structure"]
        impl crate::Writable for ClkCon3Spec {
            type Safety = crate::Unsafe;
        }
    }
}
impl core::ops::Deref for Iomap {
    type Target = iomap::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: iomap::RegisterBlock =
            unsafe { iomap::RegisterBlock::from_ptr(Iomap::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "Peripheral pin routing"]
pub type Iomap = crate::Periph<IomapSpec>;
pub struct IomapSpec;
impl crate::PeripheralSpec for IomapSpec {
    type RB = iomap::RegisterBlock;
    const ADDRESS: usize = 0x0005_101c;
    const NAME: &'static str = "Iomap";
}
#[doc = "Peripheral pin routing"]
pub mod iomap {
    #[doc = "Register block"]
    #[repr(transparent)]
    #[derive(Debug)]
    pub struct RegisterBlock {
        ptr: *mut u8,
    }
    impl RegisterBlock {
        #[doc = r" # Safety"]
        #[doc = r""]
        #[doc = r" The caller must own the described registers and ensure that"]
        #[doc = r" their addresses, alignment and access modes match the SVD"]
        #[doc = r" for the lifetime of this block and its borrowed views."]
        #[inline(always)]
        pub(crate) const unsafe fn from_ptr(ptr: *mut u8) -> Self {
            Self { ptr }
        }
        #[doc = "0x00 - Routing control 0"]
        #[inline(always)]
        pub const fn con0(&self) -> crate::generic::RegRef<'_, Con0> {
            let ptr = self.ptr.wrapping_add(0);
            crate::generic::RegRef::new(self, unsafe { Con0::from_ptr(ptr) })
        }
        #[doc = "0x04 - Routing control 1"]
        #[inline(always)]
        pub const fn con1(&self) -> crate::generic::RegRef<'_, Con1> {
            let ptr = self.ptr.wrapping_add(4);
            crate::generic::RegRef::new(self, unsafe { Con1::from_ptr(ptr) })
        }
        #[doc = "0x08 - Input channel routing"]
        #[inline(always)]
        pub const fn con2(&self) -> crate::generic::RegRef<'_, Con2> {
            let ptr = self.ptr.wrapping_add(8);
            crate::generic::RegRef::new(self, unsafe { Con2::from_ptr(ptr) })
        }
        #[doc = "0x0c - UART routing"]
        #[inline(always)]
        pub const fn con3(&self) -> crate::generic::RegRef<'_, Con3> {
            let ptr = self.ptr.wrapping_add(12);
            crate::generic::RegRef::new(self, unsafe { Con3::from_ptr(ptr) })
        }
        #[doc = "0x10..0x24 - Routing control %s"]
        #[doc = ""]
        #[doc = "<div class=\"warning\">`n` is the index of register in the array. `n == 0` corresponds to `CON4` register.</div>"]
        #[inline(always)]
        pub const fn con(&self, n: usize) -> crate::generic::RegRef<'_, Con> {
            assert!(n < 5);
            let ptr = self.ptr.wrapping_add(16).wrapping_add(n * 4);
            crate::generic::RegRef::new(self, unsafe { Con::from_ptr(ptr) })
        }
        #[doc = "Iterator for array of:"]
        #[doc = "0x10..0x24 - Routing control %s"]
        #[inline(always)]
        pub fn con_iter(&self) -> impl Iterator<Item = crate::generic::RegRef<'_, Con>> {
            (0..5).map(move |n| self.con(n))
        }
        #[doc = "0x10 - Routing control 4"]
        #[inline(always)]
        pub const fn con4(&self) -> crate::generic::RegRef<'_, Con> {
            self.con(0)
        }
        #[doc = "0x14 - Routing control 5"]
        #[inline(always)]
        pub const fn con5(&self) -> crate::generic::RegRef<'_, Con> {
            self.con(1)
        }
        #[doc = "0x18 - Routing control 6"]
        #[inline(always)]
        pub const fn con6(&self) -> crate::generic::RegRef<'_, Con> {
            self.con(2)
        }
        #[doc = "0x1c - Routing control 7"]
        #[inline(always)]
        pub const fn con7(&self) -> crate::generic::RegRef<'_, Con> {
            self.con(3)
        }
        #[doc = "0x20 - Routing control 8"]
        #[inline(always)]
        pub const fn con8(&self) -> crate::generic::RegRef<'_, Con> {
            self.con(4)
        }
    }
    pub use Con as Con0;
    pub use Con as Con1;
    pub use con as con0;
    pub use con as con1;
    #[doc = "CON2 (rw) register accessor: Input channel routing\n\nYou can [`read`](crate::Reg::read) this register and get [`con2::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con2::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@con2`] module"]
    #[doc(alias = "CON2")]
    pub type Con2 = crate::Reg<con2::Con2Spec>;
    #[doc = "Input channel routing"]
    pub mod con2 {
        #[doc = "Register `CON2` reader"]
        pub type R = crate::R<Con2Spec>;
        #[doc = "Register `CON2` writer"]
        pub type W = crate::W<Con2Spec>;
        #[doc = "Field `INPUT1` reader - Input channel 1 source (49 selects PH8)"]
        pub type Input1R = crate::FieldReader;
        #[doc = "Field `INPUT1` writer - Input channel 1 source (49 selects PH8)"]
        pub type Input1W<'a, REG> = crate::FieldWriter<'a, REG, 6>;
        impl R {
            #[doc = "Bits 8:13 - Input channel 1 source (49 selects PH8)"]
            #[inline(always)]
            pub fn input1(&self) -> Input1R {
                Input1R::new(((self.bits >> 8) & 0x3f) as u8)
            }
        }
        impl W {
            #[doc = "Bits 8:13 - Input channel 1 source (49 selects PH8)"]
            #[inline(always)]
            pub fn input1(&mut self) -> Input1W<'_, Con2Spec> {
                Input1W::new(self, 8)
            }
        }
        #[doc = "Input channel routing\n\nYou can [`read`](crate::Reg::read) this register and get [`con2::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con2::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct Con2Spec;
        impl crate::RegisterSpec for Con2Spec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`con2::R`](R) reader structure"]
        impl crate::Readable for Con2Spec {}
        #[doc = "`write(|w| ..)` method takes [`con2::W`](W) writer structure"]
        impl crate::Writable for Con2Spec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "CON3 (rw) register accessor: UART routing\n\nYou can [`read`](crate::Reg::read) this register and get [`con3::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con3::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@con3`] module"]
    #[doc(alias = "CON3")]
    pub type Con3 = crate::Reg<con3::Con3Spec>;
    #[doc = "UART routing"]
    pub mod con3 {
        #[doc = "Register `CON3` reader"]
        pub type R = crate::R<Con3Spec>;
        #[doc = "Register `CON3` writer"]
        pub type W = crate::W<Con3Spec>;
        #[doc = "Field `UART1_RX` reader - UART1 receive source (5 selects input channel 1)"]
        pub type Uart1RxR = crate::FieldReader;
        #[doc = "Field `UART1_RX` writer - UART1 receive source (5 selects input channel 1)"]
        pub type Uart1RxW<'a, REG> = crate::FieldWriter<'a, REG, 3>;
        impl R {
            #[doc = "Bits 4:6 - UART1 receive source (5 selects input channel 1)"]
            #[inline(always)]
            pub fn uart1_rx(&self) -> Uart1RxR {
                Uart1RxR::new(((self.bits >> 4) & 7) as u8)
            }
        }
        impl W {
            #[doc = "Bits 4:6 - UART1 receive source (5 selects input channel 1)"]
            #[inline(always)]
            pub fn uart1_rx(&mut self) -> Uart1RxW<'_, Con3Spec> {
                Uart1RxW::new(self, 4)
            }
        }
        #[doc = "UART routing\n\nYou can [`read`](crate::Reg::read) this register and get [`con3::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con3::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct Con3Spec;
        impl crate::RegisterSpec for Con3Spec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`con3::R`](R) reader structure"]
        impl crate::Readable for Con3Spec {}
        #[doc = "`write(|w| ..)` method takes [`con3::W`](W) writer structure"]
        impl crate::Writable for Con3Spec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "CON (rw) register accessor: Routing control %s\n\nYou can [`read`](crate::Reg::read) this register and get [`con::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@con`] module"]
    #[doc(alias = "CON")]
    pub type Con = crate::Reg<con::ConSpec>;
    #[doc = "Routing control %s"]
    pub mod con {
        #[doc = "Register `CON%s` reader"]
        pub type R = crate::R<ConSpec>;
        #[doc = "Register `CON%s` writer"]
        pub type W = crate::W<ConSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Routing control %s\n\nYou can [`read`](crate::Reg::read) this register and get [`con::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct ConSpec;
        impl crate::RegisterSpec for ConSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`con::R`](R) reader structure"]
        impl crate::Readable for ConSpec {}
        #[doc = "`write(|w| ..)` method takes [`con::W`](W) writer structure"]
        impl crate::Writable for ConSpec {
            type Safety = crate::Unsafe;
        }
    }
}
impl core::ops::Deref for Timer0 {
    type Target = timer0::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: timer0::RegisterBlock =
            unsafe { timer0::RegisterBlock::from_ptr(Timer0::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "Timer 0"]
pub type Timer0 = crate::Periph<Timer0Spec>;
pub struct Timer0Spec;
impl crate::PeripheralSpec for Timer0Spec {
    type RB = timer0::RegisterBlock;
    const ADDRESS: usize = 0x0001_0400;
    const NAME: &'static str = "Timer0";
}
#[doc = "Timer 0"]
pub mod timer0 {
    #[doc = "Register block"]
    #[repr(transparent)]
    #[derive(Debug)]
    pub struct RegisterBlock {
        ptr: *mut u8,
    }
    impl RegisterBlock {
        #[doc = r" # Safety"]
        #[doc = r""]
        #[doc = r" The caller must own the described registers and ensure that"]
        #[doc = r" their addresses, alignment and access modes match the SVD"]
        #[doc = r" for the lifetime of this block and its borrowed views."]
        #[inline(always)]
        pub(crate) const unsafe fn from_ptr(ptr: *mut u8) -> Self {
            Self { ptr }
        }
        #[doc = "0x00 - Timer control and status"]
        #[inline(always)]
        pub const fn con(&self) -> crate::generic::RegRef<'_, Con> {
            let ptr = self.ptr.wrapping_add(0);
            crate::generic::RegRef::new(self, unsafe { Con::from_ptr(ptr) })
        }
        #[doc = "0x04 - Counter"]
        #[inline(always)]
        pub const fn cnt(&self) -> crate::generic::RegRef<'_, Cnt> {
            let ptr = self.ptr.wrapping_add(4);
            crate::generic::RegRef::new(self, unsafe { Cnt::from_ptr(ptr) })
        }
        #[doc = "0x08 - Period"]
        #[inline(always)]
        pub const fn prd(&self) -> crate::generic::RegRef<'_, Prd> {
            let ptr = self.ptr.wrapping_add(8);
            crate::generic::RegRef::new(self, unsafe { Prd::from_ptr(ptr) })
        }
        #[doc = "0x0c - Pulse width modulation"]
        #[inline(always)]
        pub const fn pwm(&self) -> crate::generic::RegRef<'_, Pwm> {
            let ptr = self.ptr.wrapping_add(12);
            crate::generic::RegRef::new(self, unsafe { Pwm::from_ptr(ptr) })
        }
    }
    #[doc = "CON (rw) register accessor: Timer control and status\n\nYou can [`read`](crate::Reg::read) this register and get [`con::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@con`] module"]
    #[doc(alias = "CON")]
    pub type Con = crate::Reg<con::ConSpec>;
    #[doc = "Timer control and status"]
    pub mod con {
        #[doc = "Register `CON` reader"]
        pub type R = crate::R<ConSpec>;
        #[doc = "Register `CON` writer"]
        pub type W = crate::W<ConSpec>;
        #[doc = "Field `PRESCALE` reader - Clock divider selector in the WL82 timer encoding"]
        pub type PrescaleR = crate::FieldReader;
        #[doc = "Field `PRESCALE` writer - Clock divider selector in the WL82 timer encoding"]
        pub type PrescaleW<'a, REG> = crate::FieldWriter<'a, REG, 4>;
        #[doc = "Field `CLEAR_PENDING` writer - Write one to clear the pending interrupt"]
        pub type ClearPendingW<'a, REG> = crate::BitWriter<'a, REG>;
        #[doc = "Field `PENDING` reader - Timer interrupt pending"]
        pub type PendingR = crate::BitReader;
        impl R {
            #[doc = "Bits 4:7 - Clock divider selector in the WL82 timer encoding"]
            #[inline(always)]
            pub fn prescale(&self) -> PrescaleR {
                PrescaleR::new(((self.bits >> 4) & 0x0f) as u8)
            }
            #[doc = "Bit 15 - Timer interrupt pending"]
            #[inline(always)]
            pub fn pending(&self) -> PendingR {
                PendingR::new(((self.bits >> 15) & 1) != 0)
            }
        }
        impl W {
            #[doc = "Bits 4:7 - Clock divider selector in the WL82 timer encoding"]
            #[inline(always)]
            pub fn prescale(&mut self) -> PrescaleW<'_, ConSpec> {
                PrescaleW::new(self, 4)
            }
            #[doc = "Bit 14 - Write one to clear the pending interrupt"]
            #[inline(always)]
            pub fn clear_pending(&mut self) -> ClearPendingW<'_, ConSpec> {
                ClearPendingW::new(self, 14)
            }
        }
        #[doc = "Timer control and status\n\nYou can [`read`](crate::Reg::read) this register and get [`con::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct ConSpec;
        impl crate::RegisterSpec for ConSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`con::R`](R) reader structure"]
        impl crate::Readable for ConSpec {}
        #[doc = "`write(|w| ..)` method takes [`con::W`](W) writer structure"]
        impl crate::Writable for ConSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "CNT (rw) register accessor: Counter\n\nYou can [`read`](crate::Reg::read) this register and get [`cnt::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`cnt::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@cnt`] module"]
    #[doc(alias = "CNT")]
    pub type Cnt = crate::Reg<cnt::CntSpec>;
    #[doc = "Counter"]
    pub mod cnt {
        #[doc = "Register `CNT` reader"]
        pub type R = crate::R<CntSpec>;
        #[doc = "Register `CNT` writer"]
        pub type W = crate::W<CntSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Counter\n\nYou can [`read`](crate::Reg::read) this register and get [`cnt::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`cnt::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct CntSpec;
        impl crate::RegisterSpec for CntSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`cnt::R`](R) reader structure"]
        impl crate::Readable for CntSpec {}
        #[doc = "`write(|w| ..)` method takes [`cnt::W`](W) writer structure"]
        impl crate::Writable for CntSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "PRD (rw) register accessor: Period\n\nYou can [`read`](crate::Reg::read) this register and get [`prd::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`prd::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@prd`] module"]
    #[doc(alias = "PRD")]
    pub type Prd = crate::Reg<prd::PrdSpec>;
    #[doc = "Period"]
    pub mod prd {
        #[doc = "Register `PRD` reader"]
        pub type R = crate::R<PrdSpec>;
        #[doc = "Register `PRD` writer"]
        pub type W = crate::W<PrdSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Period\n\nYou can [`read`](crate::Reg::read) this register and get [`prd::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`prd::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct PrdSpec;
        impl crate::RegisterSpec for PrdSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`prd::R`](R) reader structure"]
        impl crate::Readable for PrdSpec {}
        #[doc = "`write(|w| ..)` method takes [`prd::W`](W) writer structure"]
        impl crate::Writable for PrdSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "PWM (rw) register accessor: Pulse width modulation\n\nYou can [`read`](crate::Reg::read) this register and get [`pwm::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`pwm::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@pwm`] module"]
    #[doc(alias = "PWM")]
    pub type Pwm = crate::Reg<pwm::PwmSpec>;
    #[doc = "Pulse width modulation"]
    pub mod pwm {
        #[doc = "Register `PWM` reader"]
        pub type R = crate::R<PwmSpec>;
        #[doc = "Register `PWM` writer"]
        pub type W = crate::W<PwmSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Pulse width modulation\n\nYou can [`read`](crate::Reg::read) this register and get [`pwm::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`pwm::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct PwmSpec;
        impl crate::RegisterSpec for PwmSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`pwm::R`](R) reader structure"]
        impl crate::Readable for PwmSpec {}
        #[doc = "`write(|w| ..)` method takes [`pwm::W`](W) writer structure"]
        impl crate::Writable for PwmSpec {
            type Safety = crate::Unsafe;
        }
    }
}
impl core::ops::Deref for Timer1 {
    type Target = timer0::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: timer0::RegisterBlock =
            unsafe { timer0::RegisterBlock::from_ptr(Timer1::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "Timer 1"]
pub type Timer1 = crate::Periph<Timer1Spec>;
pub struct Timer1Spec;
impl crate::PeripheralSpec for Timer1Spec {
    type RB = timer0::RegisterBlock;
    const ADDRESS: usize = 0x0001_0500;
    const NAME: &'static str = "Timer1";
}
#[doc = "Timer 1"]
pub use self::timer0 as timer1;
impl core::ops::Deref for Timer2 {
    type Target = timer0::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: timer0::RegisterBlock =
            unsafe { timer0::RegisterBlock::from_ptr(Timer2::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "Timer 2"]
pub type Timer2 = crate::Periph<Timer2Spec>;
pub struct Timer2Spec;
impl crate::PeripheralSpec for Timer2Spec {
    type RB = timer0::RegisterBlock;
    const ADDRESS: usize = 0x0001_0600;
    const NAME: &'static str = "Timer2";
}
#[doc = "Timer 2"]
pub use self::timer0 as timer2;
impl core::ops::Deref for Timer3 {
    type Target = timer0::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: timer0::RegisterBlock =
            unsafe { timer0::RegisterBlock::from_ptr(Timer3::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "Timer 3"]
pub type Timer3 = crate::Periph<Timer3Spec>;
pub struct Timer3Spec;
impl crate::PeripheralSpec for Timer3Spec {
    type RB = timer0::RegisterBlock;
    const ADDRESS: usize = 0x0001_0700;
    const NAME: &'static str = "Timer3";
}
#[doc = "Timer 3"]
pub use self::timer0 as timer3;
impl core::ops::Deref for Timer4 {
    type Target = timer0::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: timer0::RegisterBlock =
            unsafe { timer0::RegisterBlock::from_ptr(Timer4::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "Timer 4"]
pub type Timer4 = crate::Periph<Timer4Spec>;
pub struct Timer4Spec;
impl crate::PeripheralSpec for Timer4Spec {
    type RB = timer0::RegisterBlock;
    const ADDRESS: usize = 0x0001_0800;
    const NAME: &'static str = "Timer4";
}
#[doc = "Timer 4"]
pub use self::timer0 as timer4;
impl core::ops::Deref for Timer5 {
    type Target = timer0::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: timer0::RegisterBlock =
            unsafe { timer0::RegisterBlock::from_ptr(Timer5::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "Timer 5"]
pub type Timer5 = crate::Periph<Timer5Spec>;
pub struct Timer5Spec;
impl crate::PeripheralSpec for Timer5Spec {
    type RB = timer0::RegisterBlock;
    const ADDRESS: usize = 0x0001_0900;
    const NAME: &'static str = "Timer5";
}
#[doc = "Timer 5"]
pub use self::timer0 as timer5;
impl core::ops::Deref for Pa {
    type Target = pa::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: pa::RegisterBlock = unsafe { pa::RegisterBlock::from_ptr(Pa::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "GPIO port A"]
pub type Pa = crate::Periph<PaSpec>;
pub struct PaSpec;
impl crate::PeripheralSpec for PaSpec {
    type RB = pa::RegisterBlock;
    const ADDRESS: usize = 0x0005_0000;
    const NAME: &'static str = "Pa";
}
#[doc = "GPIO port A"]
pub mod pa {
    #[doc = "Register block"]
    #[repr(transparent)]
    #[derive(Debug)]
    pub struct RegisterBlock {
        ptr: *mut u8,
    }
    impl RegisterBlock {
        #[doc = r" # Safety"]
        #[doc = r""]
        #[doc = r" The caller must own the described registers and ensure that"]
        #[doc = r" their addresses, alignment and access modes match the SVD"]
        #[doc = r" for the lifetime of this block and its borrowed views."]
        #[inline(always)]
        pub(crate) const unsafe fn from_ptr(ptr: *mut u8) -> Self {
            Self { ptr }
        }
        #[doc = "0x00 - Output data"]
        #[inline(always)]
        pub const fn out(&self) -> crate::generic::RegRef<'_, Out> {
            let ptr = self.ptr.wrapping_add(0);
            crate::generic::RegRef::new(self, unsafe { Out::from_ptr(ptr) })
        }
        #[doc = "0x04 - Input levels"]
        #[inline(always)]
        pub const fn in_(&self) -> crate::generic::RegRef<'_, In> {
            let ptr = self.ptr.wrapping_add(4);
            crate::generic::RegRef::new(self, unsafe { In::from_ptr(ptr) })
        }
        #[doc = "0x08 - Pin direction"]
        #[inline(always)]
        pub const fn dir(&self) -> crate::generic::RegRef<'_, Dir> {
            let ptr = self.ptr.wrapping_add(8);
            crate::generic::RegRef::new(self, unsafe { Dir::from_ptr(ptr) })
        }
        #[doc = "0x0c - Digital input enable"]
        #[inline(always)]
        pub const fn die(&self) -> crate::generic::RegRef<'_, Die> {
            let ptr = self.ptr.wrapping_add(12);
            crate::generic::RegRef::new(self, unsafe { Die::from_ptr(ptr) })
        }
        #[doc = "0x10 - Pull-up enable"]
        #[inline(always)]
        pub const fn pu(&self) -> crate::generic::RegRef<'_, Pu> {
            let ptr = self.ptr.wrapping_add(16);
            crate::generic::RegRef::new(self, unsafe { Pu::from_ptr(ptr) })
        }
        #[doc = "0x14 - Pull-down enable"]
        #[inline(always)]
        pub const fn pd(&self) -> crate::generic::RegRef<'_, Pd> {
            let ptr = self.ptr.wrapping_add(20);
            crate::generic::RegRef::new(self, unsafe { Pd::from_ptr(ptr) })
        }
        #[doc = "0x18 - Drive strength control HD0"]
        #[inline(always)]
        pub const fn hd0(&self) -> crate::generic::RegRef<'_, Hd0> {
            let ptr = self.ptr.wrapping_add(24);
            crate::generic::RegRef::new(self, unsafe { Hd0::from_ptr(ptr) })
        }
        #[doc = "0x1c - Drive strength control HD"]
        #[inline(always)]
        pub const fn hd(&self) -> crate::generic::RegRef<'_, Hd> {
            let ptr = self.ptr.wrapping_add(28);
            crate::generic::RegRef::new(self, unsafe { Hd::from_ptr(ptr) })
        }
        #[doc = "0x20 - Input control DIEH"]
        #[inline(always)]
        pub const fn dieh(&self) -> crate::generic::RegRef<'_, Dieh> {
            let ptr = self.ptr.wrapping_add(32);
            crate::generic::RegRef::new(self, unsafe { Dieh::from_ptr(ptr) })
        }
    }
    #[doc = "OUT (rw) register accessor: Output data\n\nYou can [`read`](crate::Reg::read) this register and get [`out::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`out::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@out`] module"]
    #[doc(alias = "OUT")]
    pub type Out = crate::Reg<out::OutSpec>;
    #[doc = "Output data"]
    pub mod out {
        #[doc = "Register `OUT` reader"]
        pub type R = crate::R<OutSpec>;
        #[doc = "Register `OUT` writer"]
        pub type W = crate::W<OutSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Output data\n\nYou can [`read`](crate::Reg::read) this register and get [`out::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`out::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct OutSpec;
        impl crate::RegisterSpec for OutSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`out::R`](R) reader structure"]
        impl crate::Readable for OutSpec {}
        #[doc = "`write(|w| ..)` method takes [`out::W`](W) writer structure"]
        impl crate::Writable for OutSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "IN (r) register accessor: Input levels\n\nYou can [`read`](crate::Reg::read) this register and get [`in_::R`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@in_`] module"]
    #[doc(alias = "IN")]
    pub type In = crate::Reg<in_::InSpec>;
    #[doc = "Input levels"]
    pub mod in_ {
        #[doc = "Register `IN` reader"]
        pub type R = crate::R<InSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        #[doc = "Input levels\n\nYou can [`read`](crate::Reg::read) this register and get [`in_::R`](R). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct InSpec;
        impl crate::RegisterSpec for InSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`in_::R`](R) reader structure"]
        impl crate::Readable for InSpec {}
    }
    #[doc = "DIR (rw) register accessor: Pin direction\n\nYou can [`read`](crate::Reg::read) this register and get [`dir::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`dir::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@dir`] module"]
    #[doc(alias = "DIR")]
    pub type Dir = crate::Reg<dir::DirSpec>;
    #[doc = "Pin direction"]
    pub mod dir {
        #[doc = "Register `DIR` reader"]
        pub type R = crate::R<DirSpec>;
        #[doc = "Register `DIR` writer"]
        pub type W = crate::W<DirSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Pin direction\n\nYou can [`read`](crate::Reg::read) this register and get [`dir::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`dir::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct DirSpec;
        impl crate::RegisterSpec for DirSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`dir::R`](R) reader structure"]
        impl crate::Readable for DirSpec {}
        #[doc = "`write(|w| ..)` method takes [`dir::W`](W) writer structure"]
        impl crate::Writable for DirSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "DIE (rw) register accessor: Digital input enable\n\nYou can [`read`](crate::Reg::read) this register and get [`die::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`die::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@die`] module"]
    #[doc(alias = "DIE")]
    pub type Die = crate::Reg<die::DieSpec>;
    #[doc = "Digital input enable"]
    pub mod die {
        #[doc = "Register `DIE` reader"]
        pub type R = crate::R<DieSpec>;
        #[doc = "Register `DIE` writer"]
        pub type W = crate::W<DieSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Digital input enable\n\nYou can [`read`](crate::Reg::read) this register and get [`die::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`die::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct DieSpec;
        impl crate::RegisterSpec for DieSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`die::R`](R) reader structure"]
        impl crate::Readable for DieSpec {}
        #[doc = "`write(|w| ..)` method takes [`die::W`](W) writer structure"]
        impl crate::Writable for DieSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "PU (rw) register accessor: Pull-up enable\n\nYou can [`read`](crate::Reg::read) this register and get [`pu::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`pu::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@pu`] module"]
    #[doc(alias = "PU")]
    pub type Pu = crate::Reg<pu::PuSpec>;
    #[doc = "Pull-up enable"]
    pub mod pu {
        #[doc = "Register `PU` reader"]
        pub type R = crate::R<PuSpec>;
        #[doc = "Register `PU` writer"]
        pub type W = crate::W<PuSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Pull-up enable\n\nYou can [`read`](crate::Reg::read) this register and get [`pu::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`pu::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct PuSpec;
        impl crate::RegisterSpec for PuSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`pu::R`](R) reader structure"]
        impl crate::Readable for PuSpec {}
        #[doc = "`write(|w| ..)` method takes [`pu::W`](W) writer structure"]
        impl crate::Writable for PuSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "PD (rw) register accessor: Pull-down enable\n\nYou can [`read`](crate::Reg::read) this register and get [`pd::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`pd::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@pd`] module"]
    #[doc(alias = "PD")]
    pub type Pd = crate::Reg<pd::PdSpec>;
    #[doc = "Pull-down enable"]
    pub mod pd {
        #[doc = "Register `PD` reader"]
        pub type R = crate::R<PdSpec>;
        #[doc = "Register `PD` writer"]
        pub type W = crate::W<PdSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Pull-down enable\n\nYou can [`read`](crate::Reg::read) this register and get [`pd::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`pd::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct PdSpec;
        impl crate::RegisterSpec for PdSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`pd::R`](R) reader structure"]
        impl crate::Readable for PdSpec {}
        #[doc = "`write(|w| ..)` method takes [`pd::W`](W) writer structure"]
        impl crate::Writable for PdSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "HD0 (rw) register accessor: Drive strength control HD0\n\nYou can [`read`](crate::Reg::read) this register and get [`hd0::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`hd0::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@hd0`] module"]
    #[doc(alias = "HD0")]
    pub type Hd0 = crate::Reg<hd0::Hd0Spec>;
    #[doc = "Drive strength control HD0"]
    pub mod hd0 {
        #[doc = "Register `HD0` reader"]
        pub type R = crate::R<Hd0Spec>;
        #[doc = "Register `HD0` writer"]
        pub type W = crate::W<Hd0Spec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Drive strength control HD0\n\nYou can [`read`](crate::Reg::read) this register and get [`hd0::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`hd0::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct Hd0Spec;
        impl crate::RegisterSpec for Hd0Spec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`hd0::R`](R) reader structure"]
        impl crate::Readable for Hd0Spec {}
        #[doc = "`write(|w| ..)` method takes [`hd0::W`](W) writer structure"]
        impl crate::Writable for Hd0Spec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "HD (rw) register accessor: Drive strength control HD\n\nYou can [`read`](crate::Reg::read) this register and get [`hd::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`hd::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@hd`] module"]
    #[doc(alias = "HD")]
    pub type Hd = crate::Reg<hd::HdSpec>;
    #[doc = "Drive strength control HD"]
    pub mod hd {
        #[doc = "Register `HD` reader"]
        pub type R = crate::R<HdSpec>;
        #[doc = "Register `HD` writer"]
        pub type W = crate::W<HdSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Drive strength control HD\n\nYou can [`read`](crate::Reg::read) this register and get [`hd::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`hd::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct HdSpec;
        impl crate::RegisterSpec for HdSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`hd::R`](R) reader structure"]
        impl crate::Readable for HdSpec {}
        #[doc = "`write(|w| ..)` method takes [`hd::W`](W) writer structure"]
        impl crate::Writable for HdSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "DIEH (rw) register accessor: Input control DIEH\n\nYou can [`read`](crate::Reg::read) this register and get [`dieh::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`dieh::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@dieh`] module"]
    #[doc(alias = "DIEH")]
    pub type Dieh = crate::Reg<dieh::DiehSpec>;
    #[doc = "Input control DIEH"]
    pub mod dieh {
        #[doc = "Register `DIEH` reader"]
        pub type R = crate::R<DiehSpec>;
        #[doc = "Register `DIEH` writer"]
        pub type W = crate::W<DiehSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Input control DIEH\n\nYou can [`read`](crate::Reg::read) this register and get [`dieh::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`dieh::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct DiehSpec;
        impl crate::RegisterSpec for DiehSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`dieh::R`](R) reader structure"]
        impl crate::Readable for DiehSpec {}
        #[doc = "`write(|w| ..)` method takes [`dieh::W`](W) writer structure"]
        impl crate::Writable for DiehSpec {
            type Safety = crate::Unsafe;
        }
    }
}
impl core::ops::Deref for Pb {
    type Target = pa::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: pa::RegisterBlock = unsafe { pa::RegisterBlock::from_ptr(Pb::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "GPIO port B"]
pub type Pb = crate::Periph<PbSpec>;
pub struct PbSpec;
impl crate::PeripheralSpec for PbSpec {
    type RB = pa::RegisterBlock;
    const ADDRESS: usize = 0x0005_0040;
    const NAME: &'static str = "Pb";
}
#[doc = "GPIO port B"]
pub use self::pa as pb;
impl core::ops::Deref for Pc {
    type Target = pa::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: pa::RegisterBlock = unsafe { pa::RegisterBlock::from_ptr(Pc::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "GPIO port C"]
pub type Pc = crate::Periph<PcSpec>;
pub struct PcSpec;
impl crate::PeripheralSpec for PcSpec {
    type RB = pa::RegisterBlock;
    const ADDRESS: usize = 0x0005_0080;
    const NAME: &'static str = "Pc";
}
#[doc = "GPIO port C"]
pub use self::pa as pc;
impl core::ops::Deref for Pd {
    type Target = pa::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: pa::RegisterBlock = unsafe { pa::RegisterBlock::from_ptr(Pd::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "GPIO port D"]
pub type Pd = crate::Periph<PdSpec>;
pub struct PdSpec;
impl crate::PeripheralSpec for PdSpec {
    type RB = pa::RegisterBlock;
    const ADDRESS: usize = 0x0005_00c0;
    const NAME: &'static str = "Pd";
}
#[doc = "GPIO port D"]
pub use self::pa as pd;
impl core::ops::Deref for Pe {
    type Target = pa::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: pa::RegisterBlock = unsafe { pa::RegisterBlock::from_ptr(Pe::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "GPIO port E"]
pub type Pe = crate::Periph<PeSpec>;
pub struct PeSpec;
impl crate::PeripheralSpec for PeSpec {
    type RB = pa::RegisterBlock;
    const ADDRESS: usize = 0x0005_0100;
    const NAME: &'static str = "Pe";
}
#[doc = "GPIO port E"]
pub use self::pa as pe;
impl core::ops::Deref for Pf {
    type Target = pa::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: pa::RegisterBlock = unsafe { pa::RegisterBlock::from_ptr(Pf::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "GPIO port F"]
pub type Pf = crate::Periph<PfSpec>;
pub struct PfSpec;
impl crate::PeripheralSpec for PfSpec {
    type RB = pa::RegisterBlock;
    const ADDRESS: usize = 0x0005_0140;
    const NAME: &'static str = "Pf";
}
#[doc = "GPIO port F"]
pub use self::pa as pf;
impl core::ops::Deref for Pg {
    type Target = pa::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: pa::RegisterBlock = unsafe { pa::RegisterBlock::from_ptr(Pg::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "GPIO port G"]
pub type Pg = crate::Periph<PgSpec>;
pub struct PgSpec;
impl crate::PeripheralSpec for PgSpec {
    type RB = pa::RegisterBlock;
    const ADDRESS: usize = 0x0005_0180;
    const NAME: &'static str = "Pg";
}
#[doc = "GPIO port G"]
pub use self::pa as pg;
impl core::ops::Deref for Ph {
    type Target = pa::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: pa::RegisterBlock = unsafe { pa::RegisterBlock::from_ptr(Ph::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "GPIO port H"]
pub type Ph = crate::Periph<PhSpec>;
pub struct PhSpec;
impl crate::PeripheralSpec for PhSpec {
    type RB = pa::RegisterBlock;
    const ADDRESS: usize = 0x0005_01c0;
    const NAME: &'static str = "Ph";
}
#[doc = "GPIO port H"]
pub use self::pa as ph;
impl core::ops::Deref for Spi0 {
    type Target = spi0::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: spi0::RegisterBlock =
            unsafe { spi0::RegisterBlock::from_ptr(Spi0::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "Serial peripheral interface 0"]
pub type Spi0 = crate::Periph<Spi0Spec>;
pub struct Spi0Spec;
impl crate::PeripheralSpec for Spi0Spec {
    type RB = spi0::RegisterBlock;
    const ADDRESS: usize = 0x0001_1c00;
    const NAME: &'static str = "Spi0";
}
#[doc = "Serial peripheral interface 0"]
pub mod spi0 {
    #[doc = "Register block"]
    #[repr(transparent)]
    #[derive(Debug)]
    pub struct RegisterBlock {
        ptr: *mut u8,
    }
    impl RegisterBlock {
        #[doc = r" # Safety"]
        #[doc = r""]
        #[doc = r" The caller must own the described registers and ensure that"]
        #[doc = r" their addresses, alignment and access modes match the SVD"]
        #[doc = r" for the lifetime of this block and its borrowed views."]
        #[inline(always)]
        pub(crate) const unsafe fn from_ptr(ptr: *mut u8) -> Self {
            Self { ptr }
        }
        #[doc = "0x00 - SPI control and status"]
        #[inline(always)]
        pub const fn con(&self) -> crate::generic::RegRef<'_, Con> {
            let ptr = self.ptr.wrapping_add(0);
            crate::generic::RegRef::new(self, unsafe { Con::from_ptr(ptr) })
        }
        #[doc = "0x04 - SPI clock divider"]
        #[inline(always)]
        pub const fn baud(&self) -> crate::generic::RegRef<'_, Baud> {
            let ptr = self.ptr.wrapping_add(4);
            crate::generic::RegRef::new(self, unsafe { Baud::from_ptr(ptr) })
        }
        #[doc = "0x08 - SPI data buffer"]
        #[inline(always)]
        pub const fn buf(&self) -> crate::generic::RegRef<'_, Buf> {
            let ptr = self.ptr.wrapping_add(8);
            crate::generic::RegRef::new(self, unsafe { Buf::from_ptr(ptr) })
        }
        #[doc = "0x0c - SPI DMA buffer address"]
        #[inline(always)]
        pub const fn adr(&self) -> crate::generic::RegRef<'_, Adr> {
            let ptr = self.ptr.wrapping_add(12);
            crate::generic::RegRef::new(self, unsafe { Adr::from_ptr(ptr) })
        }
        #[doc = "0x10 - SPI DMA transfer count"]
        #[inline(always)]
        pub const fn cnt(&self) -> crate::generic::RegRef<'_, Cnt> {
            let ptr = self.ptr.wrapping_add(16);
            crate::generic::RegRef::new(self, unsafe { Cnt::from_ptr(ptr) })
        }
    }
    #[doc = "CON (rw) register accessor: SPI control and status\n\nYou can [`read`](crate::Reg::read) this register and get [`con::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@con`] module"]
    #[doc(alias = "CON")]
    pub type Con = crate::Reg<con::ConSpec>;
    #[doc = "SPI control and status"]
    pub mod con {
        #[doc = "Register `CON` reader"]
        pub type R = crate::R<ConSpec>;
        #[doc = "Register `CON` writer"]
        pub type W = crate::W<ConSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "SPI control and status\n\nYou can [`read`](crate::Reg::read) this register and get [`con::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct ConSpec;
        impl crate::RegisterSpec for ConSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`con::R`](R) reader structure"]
        impl crate::Readable for ConSpec {}
        #[doc = "`write(|w| ..)` method takes [`con::W`](W) writer structure"]
        impl crate::Writable for ConSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "BAUD (w) register accessor: SPI clock divider\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`baud::W`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@baud`] module"]
    #[doc(alias = "BAUD")]
    pub type Baud = crate::Reg<baud::BaudSpec>;
    #[doc = "SPI clock divider"]
    pub mod baud {
        #[doc = "Register `BAUD` writer"]
        pub type W = crate::W<BaudSpec>;
        impl core::fmt::Debug for crate::generic::Reg<BaudSpec> {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "(not readable)")
            }
        }
        impl W {}
        #[doc = "SPI clock divider\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`baud::W`](W). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct BaudSpec;
        impl crate::RegisterSpec for BaudSpec {
            type Ux = u32;
        }
        #[doc = "`write(|w| ..)` method takes [`baud::W`](W) writer structure"]
        impl crate::Writable for BaudSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "BUF (rw) register accessor: SPI data buffer\n\nYou can [`read`](crate::Reg::read) this register and get [`buf::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`buf::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@buf`] module"]
    #[doc(alias = "BUF")]
    pub type Buf = crate::Reg<buf::BufSpec>;
    #[doc = "SPI data buffer"]
    pub mod buf {
        #[doc = "Register `BUF` reader"]
        pub type R = crate::R<BufSpec>;
        #[doc = "Register `BUF` writer"]
        pub type W = crate::W<BufSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "SPI data buffer\n\nYou can [`read`](crate::Reg::read) this register and get [`buf::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`buf::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct BufSpec;
        impl crate::RegisterSpec for BufSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`buf::R`](R) reader structure"]
        impl crate::Readable for BufSpec {}
        #[doc = "`write(|w| ..)` method takes [`buf::W`](W) writer structure"]
        impl crate::Writable for BufSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "ADR (w) register accessor: SPI DMA buffer address\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`adr::W`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@adr`] module"]
    #[doc(alias = "ADR")]
    pub type Adr = crate::Reg<adr::AdrSpec>;
    #[doc = "SPI DMA buffer address"]
    pub mod adr {
        #[doc = "Register `ADR` writer"]
        pub type W = crate::W<AdrSpec>;
        impl core::fmt::Debug for crate::generic::Reg<AdrSpec> {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "(not readable)")
            }
        }
        impl W {}
        #[doc = "SPI DMA buffer address\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`adr::W`](W). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct AdrSpec;
        impl crate::RegisterSpec for AdrSpec {
            type Ux = u32;
        }
        #[doc = "`write(|w| ..)` method takes [`adr::W`](W) writer structure"]
        impl crate::Writable for AdrSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "CNT (rw) register accessor: SPI DMA transfer count\n\nYou can [`read`](crate::Reg::read) this register and get [`cnt::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`cnt::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@cnt`] module"]
    #[doc(alias = "CNT")]
    pub type Cnt = crate::Reg<cnt::CntSpec>;
    #[doc = "SPI DMA transfer count"]
    pub mod cnt {
        #[doc = "Register `CNT` reader"]
        pub type R = crate::R<CntSpec>;
        #[doc = "Register `CNT` writer"]
        pub type W = crate::W<CntSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "SPI DMA transfer count\n\nYou can [`read`](crate::Reg::read) this register and get [`cnt::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`cnt::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct CntSpec;
        impl crate::RegisterSpec for CntSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`cnt::R`](R) reader structure"]
        impl crate::Readable for CntSpec {}
        #[doc = "`write(|w| ..)` method takes [`cnt::W`](W) writer structure"]
        impl crate::Writable for CntSpec {
            type Safety = crate::Unsafe;
        }
    }
}
impl core::ops::Deref for Spi1 {
    type Target = spi0::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: spi0::RegisterBlock =
            unsafe { spi0::RegisterBlock::from_ptr(Spi1::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "Serial peripheral interface 1"]
pub type Spi1 = crate::Periph<Spi1Spec>;
pub struct Spi1Spec;
impl crate::PeripheralSpec for Spi1Spec {
    type RB = spi0::RegisterBlock;
    const ADDRESS: usize = 0x0001_1d00;
    const NAME: &'static str = "Spi1";
}
#[doc = "Serial peripheral interface 1"]
pub use self::spi0 as spi1;
impl core::ops::Deref for Spi2 {
    type Target = spi0::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: spi0::RegisterBlock =
            unsafe { spi0::RegisterBlock::from_ptr(Spi2::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "Serial peripheral interface 2"]
pub type Spi2 = crate::Periph<Spi2Spec>;
pub struct Spi2Spec;
impl crate::PeripheralSpec for Spi2Spec {
    type RB = spi0::RegisterBlock;
    const ADDRESS: usize = 0x0001_1e00;
    const NAME: &'static str = "Spi2";
}
#[doc = "Serial peripheral interface 2"]
pub use self::spi0 as spi2;
impl core::ops::Deref for Spi3 {
    type Target = spi0::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: spi0::RegisterBlock =
            unsafe { spi0::RegisterBlock::from_ptr(Spi3::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "Serial peripheral interface 3"]
pub type Spi3 = crate::Periph<Spi3Spec>;
pub struct Spi3Spec;
impl crate::PeripheralSpec for Spi3Spec {
    type RB = spi0::RegisterBlock;
    const ADDRESS: usize = 0x0001_1f00;
    const NAME: &'static str = "Spi3";
}
#[doc = "Serial peripheral interface 3"]
pub use self::spi0 as spi3;
impl core::ops::Deref for Uart0 {
    type Target = uart0::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: uart0::RegisterBlock =
            unsafe { uart0::RegisterBlock::from_ptr(Uart0::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "Asynchronous serial interface 0"]
pub type Uart0 = crate::Periph<Uart0Spec>;
pub struct Uart0Spec;
impl crate::PeripheralSpec for Uart0Spec {
    type RB = uart0::RegisterBlock;
    const ADDRESS: usize = 0x0001_2000;
    const NAME: &'static str = "Uart0";
}
#[doc = "Asynchronous serial interface 0"]
pub mod uart0 {
    #[doc = "Register block"]
    #[repr(transparent)]
    #[derive(Debug)]
    pub struct RegisterBlock {
        ptr: *mut u8,
    }
    impl RegisterBlock {
        #[doc = r" # Safety"]
        #[doc = r""]
        #[doc = r" The caller must own the described registers and ensure that"]
        #[doc = r" their addresses, alignment and access modes match the SVD"]
        #[doc = r" for the lifetime of this block and its borrowed views."]
        #[inline(always)]
        pub(crate) const unsafe fn from_ptr(ptr: *mut u8) -> Self {
            Self { ptr }
        }
        #[doc = "0x00 - UART control and status"]
        #[inline(always)]
        pub const fn con0(&self) -> crate::generic::RegRef<'_, Con0> {
            let ptr = self.ptr.wrapping_add(0);
            crate::generic::RegRef::new(self, unsafe { Con0::from_ptr(ptr) })
        }
        #[doc = "0x04 - UART control 1"]
        #[inline(always)]
        pub const fn con1(&self) -> crate::generic::RegRef<'_, Con1> {
            let ptr = self.ptr.wrapping_add(4);
            crate::generic::RegRef::new(self, unsafe { Con1::from_ptr(ptr) })
        }
        #[doc = "0x08 - UART baud rate divider"]
        #[inline(always)]
        pub const fn baud(&self) -> crate::generic::RegRef<'_, Baud> {
            let ptr = self.ptr.wrapping_add(8);
            crate::generic::RegRef::new(self, unsafe { Baud::from_ptr(ptr) })
        }
        #[doc = "0x0c - UART data buffer"]
        #[inline(always)]
        pub const fn buf(&self) -> crate::generic::RegRef<'_, Buf> {
            let ptr = self.ptr.wrapping_add(12);
            crate::generic::RegRef::new(self, unsafe { Buf::from_ptr(ptr) })
        }
        #[doc = "0x10 - Receive timeout count"]
        #[inline(always)]
        pub const fn otcnt(&self) -> crate::generic::RegRef<'_, Otcnt> {
            let ptr = self.ptr.wrapping_add(16);
            crate::generic::RegRef::new(self, unsafe { Otcnt::from_ptr(ptr) })
        }
        #[doc = "0x14 - Transmit buffer address"]
        #[inline(always)]
        pub const fn txadr(&self) -> crate::generic::RegRef<'_, Txadr> {
            let ptr = self.ptr.wrapping_add(20);
            crate::generic::RegRef::new(self, unsafe { Txadr::from_ptr(ptr) })
        }
        #[doc = "0x18 - Transmit count"]
        #[inline(always)]
        pub const fn txcnt(&self) -> crate::generic::RegRef<'_, Txcnt> {
            let ptr = self.ptr.wrapping_add(24);
            crate::generic::RegRef::new(self, unsafe { Txcnt::from_ptr(ptr) })
        }
        #[doc = "0x1c - Receive buffer start address"]
        #[inline(always)]
        pub const fn rxsadr(&self) -> crate::generic::RegRef<'_, Rxsadr> {
            let ptr = self.ptr.wrapping_add(28);
            crate::generic::RegRef::new(self, unsafe { Rxsadr::from_ptr(ptr) })
        }
        #[doc = "0x20 - Exclusive end address of the receive buffer"]
        #[inline(always)]
        pub const fn rxeadr(&self) -> crate::generic::RegRef<'_, Rxeadr> {
            let ptr = self.ptr.wrapping_add(32);
            crate::generic::RegRef::new(self, unsafe { Rxeadr::from_ptr(ptr) })
        }
        #[doc = "0x24 - Receive event threshold in bytes"]
        #[inline(always)]
        pub const fn rxcnt(&self) -> crate::generic::RegRef<'_, Rxcnt> {
            let ptr = self.ptr.wrapping_add(36);
            crate::generic::RegRef::new(self, unsafe { Rxcnt::from_ptr(ptr) })
        }
        #[doc = "0x28 - Receive byte count latched by RDC"]
        #[inline(always)]
        pub const fn hrxcnt(&self) -> crate::generic::RegRef<'_, Hrxcnt> {
            let ptr = self.ptr.wrapping_add(40);
            crate::generic::RegRef::new(self, unsafe { Hrxcnt::from_ptr(ptr) })
        }
    }
    #[doc = "CON0 (rw) register accessor: UART control and status\n\nYou can [`read`](crate::Reg::read) this register and get [`con0::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con0::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@con0`] module"]
    #[doc(alias = "CON0")]
    pub type Con0 = crate::Reg<con0::Con0Spec>;
    #[doc = "UART control and status"]
    pub mod con0 {
        #[doc = "Register `CON0` reader"]
        pub type R = crate::R<Con0Spec>;
        #[doc = "Register `CON0` writer"]
        pub type W = crate::W<Con0Spec>;
        #[doc = "Field `ENABLE` reader - Enable the UART"]
        pub type EnableR = crate::BitReader;
        #[doc = "Field `ENABLE` writer - Enable the UART"]
        pub type EnableW<'a, REG> = crate::BitWriter<'a, REG>;
        #[doc = "Field `TX_IE` reader - Transmit interrupt enable"]
        pub type TxIeR = crate::BitReader;
        #[doc = "Field `TX_IE` writer - Transmit interrupt enable"]
        pub type TxIeW<'a, REG> = crate::BitWriter<'a, REG>;
        #[doc = "Field `RX_IE` reader - Receive interrupt enable"]
        pub type RxIeR = crate::BitReader;
        #[doc = "Field `RX_IE` writer - Receive interrupt enable"]
        pub type RxIeW<'a, REG> = crate::BitWriter<'a, REG>;
        #[doc = "Field `TIMEOUT_IE` reader - Receive timeout interrupt enable"]
        pub type TimeoutIeR = crate::BitReader;
        #[doc = "Field `TIMEOUT_IE` writer - Receive timeout interrupt enable"]
        pub type TimeoutIeW<'a, REG> = crate::BitWriter<'a, REG>;
        #[doc = "Field `RX_DMA` reader - Receive into the DMA ring"]
        pub type RxDmaR = crate::BitReader;
        #[doc = "Field `RX_DMA` writer - Receive into the DMA ring"]
        pub type RxDmaW<'a, REG> = crate::BitWriter<'a, REG>;
        #[doc = "Field `RDC` writer - Write one to latch the receive count into HRXCNT and restart counting"]
        pub type RdcW<'a, REG> = crate::BitWriter<'a, REG>;
        #[doc = "Field `CLEAR_TIMEOUT` writer - Write one to acknowledge the receive timeout"]
        pub type ClearTimeoutW<'a, REG> = crate::BitWriter<'a, REG>;
        #[doc = "Field `TIMEOUT_PENDING` reader - Receive timeout pending"]
        pub type TimeoutPendingR = crate::BitReader;
        #[doc = "Field `CLEAR_RX` writer - Write one to acknowledge reception"]
        pub type ClearRxW<'a, REG> = crate::BitWriter<'a, REG>;
        #[doc = "Field `CLEAR_TX` writer - Write one to acknowledge transmission"]
        pub type ClearTxW<'a, REG> = crate::BitWriter<'a, REG>;
        #[doc = "Field `RX_PENDING` reader - Receive threshold reached"]
        pub type RxPendingR = crate::BitReader;
        #[doc = "Field `TX_PENDING` reader - Transmit pending"]
        pub type TxPendingR = crate::BitReader;
        impl R {
            #[doc = "Bit 0 - Enable the UART"]
            #[inline(always)]
            pub fn enable(&self) -> EnableR {
                EnableR::new((self.bits & 1) != 0)
            }
            #[doc = "Bit 2 - Transmit interrupt enable"]
            #[inline(always)]
            pub fn tx_ie(&self) -> TxIeR {
                TxIeR::new(((self.bits >> 2) & 1) != 0)
            }
            #[doc = "Bit 3 - Receive interrupt enable"]
            #[inline(always)]
            pub fn rx_ie(&self) -> RxIeR {
                RxIeR::new(((self.bits >> 3) & 1) != 0)
            }
            #[doc = "Bit 5 - Receive timeout interrupt enable"]
            #[inline(always)]
            pub fn timeout_ie(&self) -> TimeoutIeR {
                TimeoutIeR::new(((self.bits >> 5) & 1) != 0)
            }
            #[doc = "Bit 6 - Receive into the DMA ring"]
            #[inline(always)]
            pub fn rx_dma(&self) -> RxDmaR {
                RxDmaR::new(((self.bits >> 6) & 1) != 0)
            }
            #[doc = "Bit 11 - Receive timeout pending"]
            #[inline(always)]
            pub fn timeout_pending(&self) -> TimeoutPendingR {
                TimeoutPendingR::new(((self.bits >> 11) & 1) != 0)
            }
            #[doc = "Bit 14 - Receive threshold reached"]
            #[inline(always)]
            pub fn rx_pending(&self) -> RxPendingR {
                RxPendingR::new(((self.bits >> 14) & 1) != 0)
            }
            #[doc = "Bit 15 - Transmit pending"]
            #[inline(always)]
            pub fn tx_pending(&self) -> TxPendingR {
                TxPendingR::new(((self.bits >> 15) & 1) != 0)
            }
        }
        impl W {
            #[doc = "Bit 0 - Enable the UART"]
            #[inline(always)]
            pub fn enable(&mut self) -> EnableW<'_, Con0Spec> {
                EnableW::new(self, 0)
            }
            #[doc = "Bit 2 - Transmit interrupt enable"]
            #[inline(always)]
            pub fn tx_ie(&mut self) -> TxIeW<'_, Con0Spec> {
                TxIeW::new(self, 2)
            }
            #[doc = "Bit 3 - Receive interrupt enable"]
            #[inline(always)]
            pub fn rx_ie(&mut self) -> RxIeW<'_, Con0Spec> {
                RxIeW::new(self, 3)
            }
            #[doc = "Bit 5 - Receive timeout interrupt enable"]
            #[inline(always)]
            pub fn timeout_ie(&mut self) -> TimeoutIeW<'_, Con0Spec> {
                TimeoutIeW::new(self, 5)
            }
            #[doc = "Bit 6 - Receive into the DMA ring"]
            #[inline(always)]
            pub fn rx_dma(&mut self) -> RxDmaW<'_, Con0Spec> {
                RxDmaW::new(self, 6)
            }
            #[doc = "Bit 7 - Write one to latch the receive count into HRXCNT and restart counting"]
            #[inline(always)]
            pub fn rdc(&mut self) -> RdcW<'_, Con0Spec> {
                RdcW::new(self, 7)
            }
            #[doc = "Bit 10 - Write one to acknowledge the receive timeout"]
            #[inline(always)]
            pub fn clear_timeout(&mut self) -> ClearTimeoutW<'_, Con0Spec> {
                ClearTimeoutW::new(self, 10)
            }
            #[doc = "Bit 12 - Write one to acknowledge reception"]
            #[inline(always)]
            pub fn clear_rx(&mut self) -> ClearRxW<'_, Con0Spec> {
                ClearRxW::new(self, 12)
            }
            #[doc = "Bit 13 - Write one to acknowledge transmission"]
            #[inline(always)]
            pub fn clear_tx(&mut self) -> ClearTxW<'_, Con0Spec> {
                ClearTxW::new(self, 13)
            }
        }
        #[doc = "UART control and status\n\nYou can [`read`](crate::Reg::read) this register and get [`con0::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con0::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct Con0Spec;
        impl crate::RegisterSpec for Con0Spec {
            type Ux = u16;
        }
        #[doc = "`read()` method returns [`con0::R`](R) reader structure"]
        impl crate::Readable for Con0Spec {}
        #[doc = "`write(|w| ..)` method takes [`con0::W`](W) writer structure"]
        impl crate::Writable for Con0Spec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "CON1 (rw) register accessor: UART control 1\n\nYou can [`read`](crate::Reg::read) this register and get [`con1::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con1::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@con1`] module"]
    #[doc(alias = "CON1")]
    pub type Con1 = crate::Reg<con1::Con1Spec>;
    #[doc = "UART control 1"]
    pub mod con1 {
        #[doc = "Register `CON1` reader"]
        pub type R = crate::R<Con1Spec>;
        #[doc = "Register `CON1` writer"]
        pub type W = crate::W<Con1Spec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "UART control 1\n\nYou can [`read`](crate::Reg::read) this register and get [`con1::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con1::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct Con1Spec;
        impl crate::RegisterSpec for Con1Spec {
            type Ux = u16;
        }
        #[doc = "`read()` method returns [`con1::R`](R) reader structure"]
        impl crate::Readable for Con1Spec {}
        #[doc = "`write(|w| ..)` method takes [`con1::W`](W) writer structure"]
        impl crate::Writable for Con1Spec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "BAUD (w) register accessor: UART baud rate divider\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`baud::W`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@baud`] module"]
    #[doc(alias = "BAUD")]
    pub type Baud = crate::Reg<baud::BaudSpec>;
    #[doc = "UART baud rate divider"]
    pub mod baud {
        #[doc = "Register `BAUD` writer"]
        pub type W = crate::W<BaudSpec>;
        impl core::fmt::Debug for crate::generic::Reg<BaudSpec> {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "(not readable)")
            }
        }
        impl W {}
        #[doc = "UART baud rate divider\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`baud::W`](W). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct BaudSpec;
        impl crate::RegisterSpec for BaudSpec {
            type Ux = u16;
        }
        #[doc = "`write(|w| ..)` method takes [`baud::W`](W) writer structure"]
        impl crate::Writable for BaudSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "BUF (rw) register accessor: UART data buffer\n\nYou can [`read`](crate::Reg::read) this register and get [`buf::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`buf::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@buf`] module"]
    #[doc(alias = "BUF")]
    pub type Buf = crate::Reg<buf::BufSpec>;
    #[doc = "UART data buffer"]
    pub mod buf {
        #[doc = "Register `BUF` reader"]
        pub type R = crate::R<BufSpec>;
        #[doc = "Register `BUF` writer"]
        pub type W = crate::W<BufSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "UART data buffer\n\nYou can [`read`](crate::Reg::read) this register and get [`buf::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`buf::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct BufSpec;
        impl crate::RegisterSpec for BufSpec {
            type Ux = u8;
        }
        #[doc = "`read()` method returns [`buf::R`](R) reader structure"]
        impl crate::Readable for BufSpec {}
        #[doc = "`write(|w| ..)` method takes [`buf::W`](W) writer structure"]
        impl crate::Writable for BufSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "OTCNT (rw) register accessor: Receive timeout count\n\nYou can [`read`](crate::Reg::read) this register and get [`otcnt::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`otcnt::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@otcnt`] module"]
    #[doc(alias = "OTCNT")]
    pub type Otcnt = crate::Reg<otcnt::OtcntSpec>;
    #[doc = "Receive timeout count"]
    pub mod otcnt {
        #[doc = "Register `OTCNT` reader"]
        pub type R = crate::R<OtcntSpec>;
        #[doc = "Register `OTCNT` writer"]
        pub type W = crate::W<OtcntSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Receive timeout count\n\nYou can [`read`](crate::Reg::read) this register and get [`otcnt::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`otcnt::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct OtcntSpec;
        impl crate::RegisterSpec for OtcntSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`otcnt::R`](R) reader structure"]
        impl crate::Readable for OtcntSpec {}
        #[doc = "`write(|w| ..)` method takes [`otcnt::W`](W) writer structure"]
        impl crate::Writable for OtcntSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "TXADR (rw) register accessor: Transmit buffer address\n\nYou can [`read`](crate::Reg::read) this register and get [`txadr::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`txadr::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@txadr`] module"]
    #[doc(alias = "TXADR")]
    pub type Txadr = crate::Reg<txadr::TxadrSpec>;
    #[doc = "Transmit buffer address"]
    pub mod txadr {
        #[doc = "Register `TXADR` reader"]
        pub type R = crate::R<TxadrSpec>;
        #[doc = "Register `TXADR` writer"]
        pub type W = crate::W<TxadrSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Transmit buffer address\n\nYou can [`read`](crate::Reg::read) this register and get [`txadr::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`txadr::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct TxadrSpec;
        impl crate::RegisterSpec for TxadrSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`txadr::R`](R) reader structure"]
        impl crate::Readable for TxadrSpec {}
        #[doc = "`write(|w| ..)` method takes [`txadr::W`](W) writer structure"]
        impl crate::Writable for TxadrSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "TXCNT (w) register accessor: Transmit count\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`txcnt::W`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@txcnt`] module"]
    #[doc(alias = "TXCNT")]
    pub type Txcnt = crate::Reg<txcnt::TxcntSpec>;
    #[doc = "Transmit count"]
    pub mod txcnt {
        #[doc = "Register `TXCNT` writer"]
        pub type W = crate::W<TxcntSpec>;
        impl core::fmt::Debug for crate::generic::Reg<TxcntSpec> {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "(not readable)")
            }
        }
        impl W {}
        #[doc = "Transmit count\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`txcnt::W`](W). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct TxcntSpec;
        impl crate::RegisterSpec for TxcntSpec {
            type Ux = u16;
        }
        #[doc = "`write(|w| ..)` method takes [`txcnt::W`](W) writer structure"]
        impl crate::Writable for TxcntSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "RXSADR (rw) register accessor: Receive buffer start address\n\nYou can [`read`](crate::Reg::read) this register and get [`rxsadr::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`rxsadr::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@rxsadr`] module"]
    #[doc(alias = "RXSADR")]
    pub type Rxsadr = crate::Reg<rxsadr::RxsadrSpec>;
    #[doc = "Receive buffer start address"]
    pub mod rxsadr {
        #[doc = "Register `RXSADR` reader"]
        pub type R = crate::R<RxsadrSpec>;
        #[doc = "Register `RXSADR` writer"]
        pub type W = crate::W<RxsadrSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Receive buffer start address\n\nYou can [`read`](crate::Reg::read) this register and get [`rxsadr::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`rxsadr::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct RxsadrSpec;
        impl crate::RegisterSpec for RxsadrSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`rxsadr::R`](R) reader structure"]
        impl crate::Readable for RxsadrSpec {}
        #[doc = "`write(|w| ..)` method takes [`rxsadr::W`](W) writer structure"]
        impl crate::Writable for RxsadrSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "RXEADR (rw) register accessor: Exclusive end address of the receive buffer\n\nYou can [`read`](crate::Reg::read) this register and get [`rxeadr::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`rxeadr::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@rxeadr`] module"]
    #[doc(alias = "RXEADR")]
    pub type Rxeadr = crate::Reg<rxeadr::RxeadrSpec>;
    #[doc = "Exclusive end address of the receive buffer"]
    pub mod rxeadr {
        #[doc = "Register `RXEADR` reader"]
        pub type R = crate::R<RxeadrSpec>;
        #[doc = "Register `RXEADR` writer"]
        pub type W = crate::W<RxeadrSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Exclusive end address of the receive buffer\n\nYou can [`read`](crate::Reg::read) this register and get [`rxeadr::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`rxeadr::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct RxeadrSpec;
        impl crate::RegisterSpec for RxeadrSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`rxeadr::R`](R) reader structure"]
        impl crate::Readable for RxeadrSpec {}
        #[doc = "`write(|w| ..)` method takes [`rxeadr::W`](W) writer structure"]
        impl crate::Writable for RxeadrSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "RXCNT (rw) register accessor: Receive event threshold in bytes\n\nYou can [`read`](crate::Reg::read) this register and get [`rxcnt::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`rxcnt::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@rxcnt`] module"]
    #[doc(alias = "RXCNT")]
    pub type Rxcnt = crate::Reg<rxcnt::RxcntSpec>;
    #[doc = "Receive event threshold in bytes"]
    pub mod rxcnt {
        #[doc = "Register `RXCNT` reader"]
        pub type R = crate::R<RxcntSpec>;
        #[doc = "Register `RXCNT` writer"]
        pub type W = crate::W<RxcntSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Receive event threshold in bytes\n\nYou can [`read`](crate::Reg::read) this register and get [`rxcnt::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`rxcnt::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct RxcntSpec;
        impl crate::RegisterSpec for RxcntSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`rxcnt::R`](R) reader structure"]
        impl crate::Readable for RxcntSpec {}
        #[doc = "`write(|w| ..)` method takes [`rxcnt::W`](W) writer structure"]
        impl crate::Writable for RxcntSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "HRXCNT (r) register accessor: Receive byte count latched by RDC\n\nYou can [`read`](crate::Reg::read) this register and get [`hrxcnt::R`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@hrxcnt`] module"]
    #[doc(alias = "HRXCNT")]
    pub type Hrxcnt = crate::Reg<hrxcnt::HrxcntSpec>;
    #[doc = "Receive byte count latched by RDC"]
    pub mod hrxcnt {
        #[doc = "Register `HRXCNT` reader"]
        pub type R = crate::R<HrxcntSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        #[doc = "Receive byte count latched by RDC\n\nYou can [`read`](crate::Reg::read) this register and get [`hrxcnt::R`](R). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct HrxcntSpec;
        impl crate::RegisterSpec for HrxcntSpec {
            type Ux = u16;
        }
        #[doc = "`read()` method returns [`hrxcnt::R`](R) reader structure"]
        impl crate::Readable for HrxcntSpec {}
    }
}
impl core::ops::Deref for Uart1 {
    type Target = uart0::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: uart0::RegisterBlock =
            unsafe { uart0::RegisterBlock::from_ptr(Uart1::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "Asynchronous serial interface 1"]
pub type Uart1 = crate::Periph<Uart1Spec>;
pub struct Uart1Spec;
impl crate::PeripheralSpec for Uart1Spec {
    type RB = uart0::RegisterBlock;
    const ADDRESS: usize = 0x0001_2100;
    const NAME: &'static str = "Uart1";
}
#[doc = "Asynchronous serial interface 1"]
pub use self::uart0 as uart1;
impl core::ops::Deref for Uart2 {
    type Target = uart0::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: uart0::RegisterBlock =
            unsafe { uart0::RegisterBlock::from_ptr(Uart2::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "Asynchronous serial interface 2"]
pub type Uart2 = crate::Periph<Uart2Spec>;
pub struct Uart2Spec;
impl crate::PeripheralSpec for Uart2Spec {
    type RB = uart0::RegisterBlock;
    const ADDRESS: usize = 0x0001_2200;
    const NAME: &'static str = "Uart2";
}
#[doc = "Asynchronous serial interface 2"]
pub use self::uart0 as uart2;
impl core::ops::Deref for Alnk0 {
    type Target = alnk0::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: alnk0::RegisterBlock =
            unsafe { alnk0::RegisterBlock::from_ptr(Alnk0::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "Audio link 0"]
pub type Alnk0 = crate::Periph<Alnk0Spec>;
pub struct Alnk0Spec;
impl crate::PeripheralSpec for Alnk0Spec {
    type RB = alnk0::RegisterBlock;
    const ADDRESS: usize = 0x0001_2e00;
    const NAME: &'static str = "Alnk0";
}
#[doc = "Audio link 0"]
pub mod alnk0 {
    #[doc = "Register block"]
    #[repr(transparent)]
    #[derive(Debug)]
    pub struct RegisterBlock {
        ptr: *mut u8,
    }
    impl RegisterBlock {
        #[doc = r" # Safety"]
        #[doc = r""]
        #[doc = r" The caller must own the described registers and ensure that"]
        #[doc = r" their addresses, alignment and access modes match the SVD"]
        #[doc = r" for the lifetime of this block and its borrowed views."]
        #[inline(always)]
        pub(crate) const unsafe fn from_ptr(ptr: *mut u8) -> Self {
            Self { ptr }
        }
        #[doc = "0x00 - Audio link control and active buffer half"]
        #[inline(always)]
        pub const fn con0(&self) -> crate::generic::RegRef<'_, Con0> {
            let ptr = self.ptr.wrapping_add(0);
            crate::generic::RegRef::new(self, unsafe { Con0::from_ptr(ptr) })
        }
        #[doc = "0x04 - Audio channel configuration"]
        #[inline(always)]
        pub const fn con1(&self) -> crate::generic::RegRef<'_, Con1> {
            let ptr = self.ptr.wrapping_add(4);
            crate::generic::RegRef::new(self, unsafe { Con1::from_ptr(ptr) })
        }
        #[doc = "0x08 - Audio channel status and acknowledgement"]
        #[inline(always)]
        pub const fn con2(&self) -> crate::generic::RegRef<'_, Con2> {
            let ptr = self.ptr.wrapping_add(8);
            crate::generic::RegRef::new(self, unsafe { Con2::from_ptr(ptr) })
        }
        #[doc = "0x0c - Audio link control 3"]
        #[inline(always)]
        pub const fn con3(&self) -> crate::generic::RegRef<'_, Con3> {
            let ptr = self.ptr.wrapping_add(12);
            crate::generic::RegRef::new(self, unsafe { Con3::from_ptr(ptr) })
        }
        #[doc = "0x10..0x20 - Audio channel DMA buffer address"]
        #[inline(always)]
        pub const fn adr(&self, n: usize) -> crate::generic::RegRef<'_, Adr> {
            assert!(n < 4);
            let ptr = self.ptr.wrapping_add(16).wrapping_add(n * 4);
            crate::generic::RegRef::new(self, unsafe { Adr::from_ptr(ptr) })
        }
        #[doc = "Iterator for array of:"]
        #[doc = "0x10..0x20 - Audio channel DMA buffer address"]
        #[inline(always)]
        pub fn adr_iter(&self) -> impl Iterator<Item = crate::generic::RegRef<'_, Adr>> {
            (0..4).map(move |n| self.adr(n))
        }
        #[doc = "0x20 - Audio DMA length"]
        #[inline(always)]
        pub const fn len(&self) -> crate::generic::RegRef<'_, Len> {
            let ptr = self.ptr.wrapping_add(32);
            crate::generic::RegRef::new(self, unsafe { Len::from_ptr(ptr) })
        }
    }
    #[doc = "CON0 (rw) register accessor: Audio link control and active buffer half\n\nYou can [`read`](crate::Reg::read) this register and get [`con0::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con0::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@con0`] module"]
    #[doc(alias = "CON0")]
    pub type Con0 = crate::Reg<con0::Con0Spec>;
    #[doc = "Audio link control and active buffer half"]
    pub mod con0 {
        #[doc = "Register `CON0` reader"]
        pub type R = crate::R<Con0Spec>;
        #[doc = "Register `CON0` writer"]
        pub type W = crate::W<Con0Spec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Audio link control and active buffer half\n\nYou can [`read`](crate::Reg::read) this register and get [`con0::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con0::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct Con0Spec;
        impl crate::RegisterSpec for Con0Spec {
            type Ux = u16;
        }
        #[doc = "`read()` method returns [`con0::R`](R) reader structure"]
        impl crate::Readable for Con0Spec {}
        #[doc = "`write(|w| ..)` method takes [`con0::W`](W) writer structure"]
        impl crate::Writable for Con0Spec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "CON1 (rw) register accessor: Audio channel configuration\n\nYou can [`read`](crate::Reg::read) this register and get [`con1::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con1::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@con1`] module"]
    #[doc(alias = "CON1")]
    pub type Con1 = crate::Reg<con1::Con1Spec>;
    #[doc = "Audio channel configuration"]
    pub mod con1 {
        #[doc = "Register `CON1` reader"]
        pub type R = crate::R<Con1Spec>;
        #[doc = "Register `CON1` writer"]
        pub type W = crate::W<Con1Spec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Audio channel configuration\n\nYou can [`read`](crate::Reg::read) this register and get [`con1::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con1::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct Con1Spec;
        impl crate::RegisterSpec for Con1Spec {
            type Ux = u16;
        }
        #[doc = "`read()` method returns [`con1::R`](R) reader structure"]
        impl crate::Readable for Con1Spec {}
        #[doc = "`write(|w| ..)` method takes [`con1::W`](W) writer structure"]
        impl crate::Writable for Con1Spec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "CON2 (rw) register accessor: Audio channel status and acknowledgement\n\nYou can [`read`](crate::Reg::read) this register and get [`con2::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con2::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@con2`] module"]
    #[doc(alias = "CON2")]
    pub type Con2 = crate::Reg<con2::Con2Spec>;
    #[doc = "Audio channel status and acknowledgement"]
    pub mod con2 {
        #[doc = "Register `CON2` reader"]
        pub type R = crate::R<Con2Spec>;
        #[doc = "Register `CON2` writer"]
        pub type W = crate::W<Con2Spec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Audio channel status and acknowledgement\n\nYou can [`read`](crate::Reg::read) this register and get [`con2::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con2::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct Con2Spec;
        impl crate::RegisterSpec for Con2Spec {
            type Ux = u8;
        }
        #[doc = "`read()` method returns [`con2::R`](R) reader structure"]
        impl crate::Readable for Con2Spec {}
        #[doc = "`write(|w| ..)` method takes [`con2::W`](W) writer structure"]
        impl crate::Writable for Con2Spec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "CON3 (rw) register accessor: Audio link control 3\n\nYou can [`read`](crate::Reg::read) this register and get [`con3::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con3::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@con3`] module"]
    #[doc(alias = "CON3")]
    pub type Con3 = crate::Reg<con3::Con3Spec>;
    #[doc = "Audio link control 3"]
    pub mod con3 {
        #[doc = "Register `CON3` reader"]
        pub type R = crate::R<Con3Spec>;
        #[doc = "Register `CON3` writer"]
        pub type W = crate::W<Con3Spec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Audio link control 3\n\nYou can [`read`](crate::Reg::read) this register and get [`con3::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con3::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct Con3Spec;
        impl crate::RegisterSpec for Con3Spec {
            type Ux = u8;
        }
        #[doc = "`read()` method returns [`con3::R`](R) reader structure"]
        impl crate::Readable for Con3Spec {}
        #[doc = "`write(|w| ..)` method takes [`con3::W`](W) writer structure"]
        impl crate::Writable for Con3Spec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "ADR (w) register accessor: Audio channel DMA buffer address\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`adr::W`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@adr`] module"]
    #[doc(alias = "ADR")]
    pub type Adr = crate::Reg<adr::AdrSpec>;
    #[doc = "Audio channel DMA buffer address"]
    pub mod adr {
        #[doc = "Register `ADR[%s]` writer"]
        pub type W = crate::W<AdrSpec>;
        impl core::fmt::Debug for crate::generic::Reg<AdrSpec> {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "(not readable)")
            }
        }
        impl W {}
        #[doc = "Audio channel DMA buffer address\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`adr::W`](W). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct AdrSpec;
        impl crate::RegisterSpec for AdrSpec {
            type Ux = u32;
        }
        #[doc = "`write(|w| ..)` method takes [`adr::W`](W) writer structure"]
        impl crate::Writable for AdrSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "LEN (w) register accessor: Audio DMA length\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`len::W`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@len`] module"]
    #[doc(alias = "LEN")]
    pub type Len = crate::Reg<len::LenSpec>;
    #[doc = "Audio DMA length"]
    pub mod len {
        #[doc = "Register `LEN` writer"]
        pub type W = crate::W<LenSpec>;
        impl core::fmt::Debug for crate::generic::Reg<LenSpec> {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "(not readable)")
            }
        }
        impl W {}
        #[doc = "Audio DMA length\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`len::W`](W). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct LenSpec;
        impl crate::RegisterSpec for LenSpec {
            type Ux = u16;
        }
        #[doc = "`write(|w| ..)` method takes [`len::W`](W) writer structure"]
        impl crate::Writable for LenSpec {
            type Safety = crate::Unsafe;
        }
    }
}
impl core::ops::Deref for Dma {
    type Target = dma::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: dma::RegisterBlock =
            unsafe { dma::RegisterBlock::from_ptr(Dma::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "DMA priority and message registers"]
pub type Dma = crate::Periph<DmaSpec>;
pub struct DmaSpec;
impl crate::PeripheralSpec for DmaSpec {
    type RB = dma::RegisterBlock;
    const ADDRESS: usize = 0x0001_3f00;
    const NAME: &'static str = "Dma";
}
#[doc = "DMA priority and message registers"]
pub mod dma {
    #[doc = "Register block"]
    #[repr(transparent)]
    #[derive(Debug)]
    pub struct RegisterBlock {
        ptr: *mut u8,
    }
    impl RegisterBlock {
        #[doc = r" # Safety"]
        #[doc = r""]
        #[doc = r" The caller must own the described registers and ensure that"]
        #[doc = r" their addresses, alignment and access modes match the SVD"]
        #[doc = r" for the lifetime of this block and its borrowed views."]
        #[inline(always)]
        pub(crate) const unsafe fn from_ptr(ptr: *mut u8) -> Self {
            Self { ptr }
        }
        #[doc = "0x00..0x14 - DMA priority word"]
        #[inline(always)]
        pub const fn pri(&self, n: usize) -> crate::generic::RegRef<'_, Pri> {
            assert!(n < 5);
            let ptr = self.ptr.wrapping_add(0).wrapping_add(n * 4);
            crate::generic::RegRef::new(self, unsafe { Pri::from_ptr(ptr) })
        }
        #[doc = "Iterator for array of:"]
        #[doc = "0x00..0x14 - DMA priority word"]
        #[inline(always)]
        pub fn pri_iter(&self) -> impl Iterator<Item = crate::generic::RegRef<'_, Pri>> {
            (0..5).map(move |n| self.pri(n))
        }
        #[doc = "0x20 - DMA message"]
        #[inline(always)]
        pub const fn msg(&self) -> crate::generic::RegRef<'_, Msg> {
            let ptr = self.ptr.wrapping_add(32);
            crate::generic::RegRef::new(self, unsafe { Msg::from_ptr(ptr) })
        }
        #[doc = "0x24 - DMA message channel"]
        #[inline(always)]
        pub const fn msg_ch(&self) -> crate::generic::RegRef<'_, MsgCh> {
            let ptr = self.ptr.wrapping_add(36);
            crate::generic::RegRef::new(self, unsafe { MsgCh::from_ptr(ptr) })
        }
        #[doc = "0x28 - DMA read high word"]
        #[inline(always)]
        pub const fn rdh(&self) -> crate::generic::RegRef<'_, Rdh> {
            let ptr = self.ptr.wrapping_add(40);
            crate::generic::RegRef::new(self, unsafe { Rdh::from_ptr(ptr) })
        }
        #[doc = "0x2c - DMA write low word"]
        #[inline(always)]
        pub const fn wrl(&self) -> crate::generic::RegRef<'_, Wrl> {
            let ptr = self.ptr.wrapping_add(44);
            crate::generic::RegRef::new(self, unsafe { Wrl::from_ptr(ptr) })
        }
        #[doc = "0x30 - DMA write high word"]
        #[inline(always)]
        pub const fn wrh(&self) -> crate::generic::RegRef<'_, Wrh> {
            let ptr = self.ptr.wrapping_add(48);
            crate::generic::RegRef::new(self, unsafe { Wrh::from_ptr(ptr) })
        }
    }
    #[doc = "PRI (rw) register accessor: DMA priority word\n\nYou can [`read`](crate::Reg::read) this register and get [`pri::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`pri::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@pri`] module"]
    #[doc(alias = "PRI")]
    pub type Pri = crate::Reg<pri::PriSpec>;
    #[doc = "DMA priority word"]
    pub mod pri {
        #[doc = "Register `PRI[%s]` reader"]
        pub type R = crate::R<PriSpec>;
        #[doc = "Register `PRI[%s]` writer"]
        pub type W = crate::W<PriSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "DMA priority word\n\nYou can [`read`](crate::Reg::read) this register and get [`pri::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`pri::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct PriSpec;
        impl crate::RegisterSpec for PriSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`pri::R`](R) reader structure"]
        impl crate::Readable for PriSpec {}
        #[doc = "`write(|w| ..)` method takes [`pri::W`](W) writer structure"]
        impl crate::Writable for PriSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "MSG (rw) register accessor: DMA message\n\nYou can [`read`](crate::Reg::read) this register and get [`msg::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`msg::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@msg`] module"]
    #[doc(alias = "MSG")]
    pub type Msg = crate::Reg<msg::MsgSpec>;
    #[doc = "DMA message"]
    pub mod msg {
        #[doc = "Register `MSG` reader"]
        pub type R = crate::R<MsgSpec>;
        #[doc = "Register `MSG` writer"]
        pub type W = crate::W<MsgSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "DMA message\n\nYou can [`read`](crate::Reg::read) this register and get [`msg::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`msg::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct MsgSpec;
        impl crate::RegisterSpec for MsgSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`msg::R`](R) reader structure"]
        impl crate::Readable for MsgSpec {}
        #[doc = "`write(|w| ..)` method takes [`msg::W`](W) writer structure"]
        impl crate::Writable for MsgSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "MSG_CH (r) register accessor: DMA message channel\n\nYou can [`read`](crate::Reg::read) this register and get [`msg_ch::R`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@msg_ch`] module"]
    #[doc(alias = "MSG_CH")]
    pub type MsgCh = crate::Reg<msg_ch::MsgChSpec>;
    #[doc = "DMA message channel"]
    pub mod msg_ch {
        #[doc = "Register `MSG_CH` reader"]
        pub type R = crate::R<MsgChSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        #[doc = "DMA message channel\n\nYou can [`read`](crate::Reg::read) this register and get [`msg_ch::R`](R). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct MsgChSpec;
        impl crate::RegisterSpec for MsgChSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`msg_ch::R`](R) reader structure"]
        impl crate::Readable for MsgChSpec {}
    }
    #[doc = "RDH (rw) register accessor: DMA read high word\n\nYou can [`read`](crate::Reg::read) this register and get [`rdh::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`rdh::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@rdh`] module"]
    #[doc(alias = "RDH")]
    pub type Rdh = crate::Reg<rdh::RdhSpec>;
    #[doc = "DMA read high word"]
    pub mod rdh {
        #[doc = "Register `RDH` reader"]
        pub type R = crate::R<RdhSpec>;
        #[doc = "Register `RDH` writer"]
        pub type W = crate::W<RdhSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "DMA read high word\n\nYou can [`read`](crate::Reg::read) this register and get [`rdh::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`rdh::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct RdhSpec;
        impl crate::RegisterSpec for RdhSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`rdh::R`](R) reader structure"]
        impl crate::Readable for RdhSpec {}
        #[doc = "`write(|w| ..)` method takes [`rdh::W`](W) writer structure"]
        impl crate::Writable for RdhSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "WRL (rw) register accessor: DMA write low word\n\nYou can [`read`](crate::Reg::read) this register and get [`wrl::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`wrl::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@wrl`] module"]
    #[doc(alias = "WRL")]
    pub type Wrl = crate::Reg<wrl::WrlSpec>;
    #[doc = "DMA write low word"]
    pub mod wrl {
        #[doc = "Register `WRL` reader"]
        pub type R = crate::R<WrlSpec>;
        #[doc = "Register `WRL` writer"]
        pub type W = crate::W<WrlSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "DMA write low word\n\nYou can [`read`](crate::Reg::read) this register and get [`wrl::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`wrl::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct WrlSpec;
        impl crate::RegisterSpec for WrlSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`wrl::R`](R) reader structure"]
        impl crate::Readable for WrlSpec {}
        #[doc = "`write(|w| ..)` method takes [`wrl::W`](W) writer structure"]
        impl crate::Writable for WrlSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "WRH (rw) register accessor: DMA write high word\n\nYou can [`read`](crate::Reg::read) this register and get [`wrh::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`wrh::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@wrh`] module"]
    #[doc(alias = "WRH")]
    pub type Wrh = crate::Reg<wrh::WrhSpec>;
    #[doc = "DMA write high word"]
    pub mod wrh {
        #[doc = "Register `WRH` reader"]
        pub type R = crate::R<WrhSpec>;
        #[doc = "Register `WRH` writer"]
        pub type W = crate::W<WrhSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "DMA write high word\n\nYou can [`read`](crate::Reg::read) this register and get [`wrh::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`wrh::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct WrhSpec;
        impl crate::RegisterSpec for WrhSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`wrh::R`](R) reader structure"]
        impl crate::Readable for WrhSpec {}
        #[doc = "`write(|w| ..)` method takes [`wrh::W`](W) writer structure"]
        impl crate::Writable for WrhSpec {
            type Safety = crate::Unsafe;
        }
    }
}
impl core::ops::Deref for Dcp {
    type Target = dcp::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: dcp::RegisterBlock =
            unsafe { dcp::RegisterBlock::from_ptr(Dcp::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "DMA memory copy engine"]
pub type Dcp = crate::Periph<DcpSpec>;
pub struct DcpSpec;
impl crate::PeripheralSpec for DcpSpec {
    type RB = dcp::RegisterBlock;
    const ADDRESS: usize = 0x0004_1300;
    const NAME: &'static str = "Dcp";
}
#[doc = "DMA memory copy engine"]
pub mod dcp {
    #[doc = "Register block"]
    #[repr(transparent)]
    #[derive(Debug)]
    pub struct RegisterBlock {
        ptr: *mut u8,
    }
    impl RegisterBlock {
        #[doc = r" # Safety"]
        #[doc = r""]
        #[doc = r" The caller must own the described registers and ensure that"]
        #[doc = r" their addresses, alignment and access modes match the SVD"]
        #[doc = r" for the lifetime of this block and its borrowed views."]
        #[inline(always)]
        pub(crate) const unsafe fn from_ptr(ptr: *mut u8) -> Self {
            Self { ptr }
        }
        #[doc = "0x00 - Copy engine control and status"]
        #[inline(always)]
        pub const fn con(&self) -> crate::generic::RegRef<'_, Con> {
            let ptr = self.ptr.wrapping_add(0);
            crate::generic::RegRef::new(self, unsafe { Con::from_ptr(ptr) })
        }
        #[doc = "0x04 - Copy task descriptor address"]
        #[inline(always)]
        pub const fn adr(&self) -> crate::generic::RegRef<'_, Adr> {
            let ptr = self.ptr.wrapping_add(4);
            crate::generic::RegRef::new(self, unsafe { Adr::from_ptr(ptr) })
        }
    }
    #[doc = "CON (rw) register accessor: Copy engine control and status\n\nYou can [`read`](crate::Reg::read) this register and get [`con::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@con`] module"]
    #[doc(alias = "CON")]
    pub type Con = crate::Reg<con::ConSpec>;
    #[doc = "Copy engine control and status"]
    pub mod con {
        #[doc = "Register `CON` reader"]
        pub type R = crate::R<ConSpec>;
        #[doc = "Register `CON` writer"]
        pub type W = crate::W<ConSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Copy engine control and status\n\nYou can [`read`](crate::Reg::read) this register and get [`con::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct ConSpec;
        impl crate::RegisterSpec for ConSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`con::R`](R) reader structure"]
        impl crate::Readable for ConSpec {}
        #[doc = "`write(|w| ..)` method takes [`con::W`](W) writer structure"]
        impl crate::Writable for ConSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "ADR (rw) register accessor: Copy task descriptor address\n\nYou can [`read`](crate::Reg::read) this register and get [`adr::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`adr::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@adr`] module"]
    #[doc(alias = "ADR")]
    pub type Adr = crate::Reg<adr::AdrSpec>;
    #[doc = "Copy task descriptor address"]
    pub mod adr {
        #[doc = "Register `ADR` reader"]
        pub type R = crate::R<AdrSpec>;
        #[doc = "Register `ADR` writer"]
        pub type W = crate::W<AdrSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "Copy task descriptor address\n\nYou can [`read`](crate::Reg::read) this register and get [`adr::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`adr::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct AdrSpec;
        impl crate::RegisterSpec for AdrSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`adr::R`](R) reader structure"]
        impl crate::Readable for AdrSpec {}
        #[doc = "`write(|w| ..)` method takes [`adr::W`](W) writer structure"]
        impl crate::Writable for AdrSpec {
            type Safety = crate::Unsafe;
        }
    }
}
impl core::ops::Deref for Fft {
    type Target = fft::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: fft::RegisterBlock =
            unsafe { fft::RegisterBlock::from_ptr(Fft::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "Shared FFT and vector engine"]
pub type Fft = crate::Periph<FftSpec>;
pub struct FftSpec;
impl crate::PeripheralSpec for FftSpec {
    type RB = fft::RegisterBlock;
    const ADDRESS: usize = 0x01ee_0400;
    const NAME: &'static str = "Fft";
}
#[doc = "Shared FFT and vector engine"]
pub mod fft {
    #[doc = "Register block"]
    #[repr(transparent)]
    #[derive(Debug)]
    pub struct RegisterBlock {
        ptr: *mut u8,
    }
    impl RegisterBlock {
        #[doc = r" # Safety"]
        #[doc = r""]
        #[doc = r" The caller must own the described registers and ensure that"]
        #[doc = r" their addresses, alignment and access modes match the SVD"]
        #[doc = r" for the lifetime of this block and its borrowed views."]
        #[inline(always)]
        pub(crate) const unsafe fn from_ptr(ptr: *mut u8) -> Self {
            Self { ptr }
        }
        #[doc = "0x00 - FFT and vector control and completion status"]
        #[inline(always)]
        pub const fn con(&self) -> crate::generic::RegRef<'_, Con> {
            let ptr = self.ptr.wrapping_add(0);
            crate::generic::RegRef::new(self, unsafe { Con::from_ptr(ptr) })
        }
        #[doc = "0x04 - Internal SRAM job descriptor address"]
        #[inline(always)]
        pub const fn cadr(&self) -> crate::generic::RegRef<'_, Cadr> {
            let ptr = self.ptr.wrapping_add(4);
            crate::generic::RegRef::new(self, unsafe { Cadr::from_ptr(ptr) })
        }
    }
    #[doc = "CON (rw) register accessor: FFT and vector control and completion status\n\nYou can [`read`](crate::Reg::read) this register and get [`con::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@con`] module"]
    #[doc(alias = "CON")]
    pub type Con = crate::Reg<con::ConSpec>;
    #[doc = "FFT and vector control and completion status"]
    pub mod con {
        #[doc = "Register `CON` reader"]
        pub type R = crate::R<ConSpec>;
        #[doc = "Register `CON` writer"]
        pub type W = crate::W<ConSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "FFT and vector control and completion status\n\nYou can [`read`](crate::Reg::read) this register and get [`con::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct ConSpec;
        impl crate::RegisterSpec for ConSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`con::R`](R) reader structure"]
        impl crate::Readable for ConSpec {}
        #[doc = "`write(|w| ..)` method takes [`con::W`](W) writer structure"]
        impl crate::Writable for ConSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "CADR (w) register accessor: Internal SRAM job descriptor address\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`cadr::W`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@cadr`] module"]
    #[doc(alias = "CADR")]
    pub type Cadr = crate::Reg<cadr::CadrSpec>;
    #[doc = "Internal SRAM job descriptor address"]
    pub mod cadr {
        #[doc = "Register `CADR` writer"]
        pub type W = crate::W<CadrSpec>;
        impl core::fmt::Debug for crate::generic::Reg<CadrSpec> {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "(not readable)")
            }
        }
        impl W {}
        #[doc = "Internal SRAM job descriptor address\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`cadr::W`](W). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct CadrSpec;
        impl crate::RegisterSpec for CadrSpec {
            type Ux = u32;
        }
        #[doc = "`write(|w| ..)` method takes [`cadr::W`](W) writer structure"]
        impl crate::Writable for CadrSpec {
            type Safety = crate::Unsafe;
        }
    }
}
impl core::ops::Deref for Aes {
    type Target = aes::RegisterBlock;
    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        const BLOCK: aes::RegisterBlock =
            unsafe { aes::RegisterBlock::from_ptr(Aes::PTR.cast_mut()) };
        &BLOCK
    }
}
#[doc = "AES block engine"]
pub type Aes = crate::Periph<AesSpec>;
pub struct AesSpec;
impl crate::PeripheralSpec for AesSpec {
    type RB = aes::RegisterBlock;
    const ADDRESS: usize = 0x0004_1200;
    const NAME: &'static str = "Aes";
}
#[doc = "AES block engine"]
pub mod aes {
    #[doc = "Register block"]
    #[repr(transparent)]
    #[derive(Debug)]
    pub struct RegisterBlock {
        ptr: *mut u8,
    }
    impl RegisterBlock {
        #[doc = r" # Safety"]
        #[doc = r""]
        #[doc = r" The caller must own the described registers and ensure that"]
        #[doc = r" their addresses, alignment and access modes match the SVD"]
        #[doc = r" for the lifetime of this block and its borrowed views."]
        #[inline(always)]
        pub(crate) const unsafe fn from_ptr(ptr: *mut u8) -> Self {
            Self { ptr }
        }
        #[doc = "0x00 - AES control and status"]
        #[inline(always)]
        pub const fn con(&self) -> crate::generic::RegRef<'_, Con> {
            let ptr = self.ptr.wrapping_add(0);
            crate::generic::RegRef::new(self, unsafe { Con::from_ptr(ptr) })
        }
        #[doc = "0x04 - Input port for successive block words"]
        #[inline(always)]
        pub const fn datin(&self) -> crate::generic::RegRef<'_, Datin> {
            let ptr = self.ptr.wrapping_add(4);
            crate::generic::RegRef::new(self, unsafe { Datin::from_ptr(ptr) })
        }
        #[doc = "0x08 - Input port for successive key words"]
        #[inline(always)]
        pub const fn key(&self) -> crate::generic::RegRef<'_, Key> {
            let ptr = self.ptr.wrapping_add(8);
            crate::generic::RegRef::new(self, unsafe { Key::from_ptr(ptr) })
        }
        #[doc = "0x0c - Encryption result word 0"]
        #[inline(always)]
        pub const fn encres0(&self) -> crate::generic::RegRef<'_, Encres0> {
            let ptr = self.ptr.wrapping_add(12);
            crate::generic::RegRef::new(self, unsafe { Encres0::from_ptr(ptr) })
        }
        #[doc = "0x10 - Encryption result word 1"]
        #[inline(always)]
        pub const fn encres1(&self) -> crate::generic::RegRef<'_, Encres1> {
            let ptr = self.ptr.wrapping_add(16);
            crate::generic::RegRef::new(self, unsafe { Encres1::from_ptr(ptr) })
        }
        #[doc = "0x14 - Encryption result word 2"]
        #[inline(always)]
        pub const fn encres2(&self) -> crate::generic::RegRef<'_, Encres2> {
            let ptr = self.ptr.wrapping_add(20);
            crate::generic::RegRef::new(self, unsafe { Encres2::from_ptr(ptr) })
        }
        #[doc = "0x18 - Encryption result word 3"]
        #[inline(always)]
        pub const fn encres3(&self) -> crate::generic::RegRef<'_, Encres3> {
            let ptr = self.ptr.wrapping_add(24);
            crate::generic::RegRef::new(self, unsafe { Encres3::from_ptr(ptr) })
        }
        #[doc = "0x1c - Decryption result word 0"]
        #[inline(always)]
        pub const fn decres0(&self) -> crate::generic::RegRef<'_, Decres0> {
            let ptr = self.ptr.wrapping_add(28);
            crate::generic::RegRef::new(self, unsafe { Decres0::from_ptr(ptr) })
        }
        #[doc = "0x20 - Decryption result word 1"]
        #[inline(always)]
        pub const fn decres1(&self) -> crate::generic::RegRef<'_, Decres1> {
            let ptr = self.ptr.wrapping_add(32);
            crate::generic::RegRef::new(self, unsafe { Decres1::from_ptr(ptr) })
        }
        #[doc = "0x24 - Decryption result word 2"]
        #[inline(always)]
        pub const fn decres2(&self) -> crate::generic::RegRef<'_, Decres2> {
            let ptr = self.ptr.wrapping_add(36);
            crate::generic::RegRef::new(self, unsafe { Decres2::from_ptr(ptr) })
        }
        #[doc = "0x28 - Decryption result word 3"]
        #[inline(always)]
        pub const fn decres3(&self) -> crate::generic::RegRef<'_, Decres3> {
            let ptr = self.ptr.wrapping_add(40);
            crate::generic::RegRef::new(self, unsafe { Decres3::from_ptr(ptr) })
        }
    }
    #[doc = "CON (rw) register accessor: AES control and status\n\nYou can [`read`](crate::Reg::read) this register and get [`con::R`]. You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con::W`]. You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@con`] module"]
    #[doc(alias = "CON")]
    pub type Con = crate::Reg<con::ConSpec>;
    #[doc = "AES control and status"]
    pub mod con {
        #[doc = "Register `CON` reader"]
        pub type R = crate::R<ConSpec>;
        #[doc = "Register `CON` writer"]
        pub type W = crate::W<ConSpec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        impl W {}
        #[doc = "AES control and status\n\nYou can [`read`](crate::Reg::read) this register and get [`con::R`](R). You can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`con::W`](W). You can also [`modify`](crate::Reg::modify) this register. See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct ConSpec;
        impl crate::RegisterSpec for ConSpec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`con::R`](R) reader structure"]
        impl crate::Readable for ConSpec {}
        #[doc = "`write(|w| ..)` method takes [`con::W`](W) writer structure"]
        impl crate::Writable for ConSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "DATIN (w) register accessor: Input port for successive block words\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`datin::W`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@datin`] module"]
    #[doc(alias = "DATIN")]
    pub type Datin = crate::Reg<datin::DatinSpec>;
    #[doc = "Input port for successive block words"]
    pub mod datin {
        #[doc = "Register `DATIN` writer"]
        pub type W = crate::W<DatinSpec>;
        impl core::fmt::Debug for crate::generic::Reg<DatinSpec> {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "(not readable)")
            }
        }
        impl W {}
        #[doc = "Input port for successive block words\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`datin::W`](W). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct DatinSpec;
        impl crate::RegisterSpec for DatinSpec {
            type Ux = u32;
        }
        #[doc = "`write(|w| ..)` method takes [`datin::W`](W) writer structure"]
        impl crate::Writable for DatinSpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "KEY (w) register accessor: Input port for successive key words\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`key::W`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@key`] module"]
    #[doc(alias = "KEY")]
    pub type Key = crate::Reg<key::KeySpec>;
    #[doc = "Input port for successive key words"]
    pub mod key {
        #[doc = "Register `KEY` writer"]
        pub type W = crate::W<KeySpec>;
        impl core::fmt::Debug for crate::generic::Reg<KeySpec> {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "(not readable)")
            }
        }
        impl W {}
        #[doc = "Input port for successive key words\n\nYou can [`write_with_zero`](crate::Reg::write_with_zero) this register using [`key::W`](W). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct KeySpec;
        impl crate::RegisterSpec for KeySpec {
            type Ux = u32;
        }
        #[doc = "`write(|w| ..)` method takes [`key::W`](W) writer structure"]
        impl crate::Writable for KeySpec {
            type Safety = crate::Unsafe;
        }
    }
    #[doc = "ENCRES0 (r) register accessor: Encryption result word 0\n\nYou can [`read`](crate::Reg::read) this register and get [`encres0::R`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@encres0`] module"]
    #[doc(alias = "ENCRES0")]
    pub type Encres0 = crate::Reg<encres0::Encres0Spec>;
    #[doc = "Encryption result word 0"]
    pub mod encres0 {
        #[doc = "Register `ENCRES0` reader"]
        pub type R = crate::R<Encres0Spec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        #[doc = "Encryption result word 0\n\nYou can [`read`](crate::Reg::read) this register and get [`encres0::R`](R). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct Encres0Spec;
        impl crate::RegisterSpec for Encres0Spec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`encres0::R`](R) reader structure"]
        impl crate::Readable for Encres0Spec {}
    }
    #[doc = "ENCRES1 (r) register accessor: Encryption result word 1\n\nYou can [`read`](crate::Reg::read) this register and get [`encres1::R`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@encres1`] module"]
    #[doc(alias = "ENCRES1")]
    pub type Encres1 = crate::Reg<encres1::Encres1Spec>;
    #[doc = "Encryption result word 1"]
    pub mod encres1 {
        #[doc = "Register `ENCRES1` reader"]
        pub type R = crate::R<Encres1Spec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        #[doc = "Encryption result word 1\n\nYou can [`read`](crate::Reg::read) this register and get [`encres1::R`](R). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct Encres1Spec;
        impl crate::RegisterSpec for Encres1Spec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`encres1::R`](R) reader structure"]
        impl crate::Readable for Encres1Spec {}
    }
    #[doc = "ENCRES2 (r) register accessor: Encryption result word 2\n\nYou can [`read`](crate::Reg::read) this register and get [`encres2::R`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@encres2`] module"]
    #[doc(alias = "ENCRES2")]
    pub type Encres2 = crate::Reg<encres2::Encres2Spec>;
    #[doc = "Encryption result word 2"]
    pub mod encres2 {
        #[doc = "Register `ENCRES2` reader"]
        pub type R = crate::R<Encres2Spec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        #[doc = "Encryption result word 2\n\nYou can [`read`](crate::Reg::read) this register and get [`encres2::R`](R). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct Encres2Spec;
        impl crate::RegisterSpec for Encres2Spec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`encres2::R`](R) reader structure"]
        impl crate::Readable for Encres2Spec {}
    }
    #[doc = "ENCRES3 (r) register accessor: Encryption result word 3\n\nYou can [`read`](crate::Reg::read) this register and get [`encres3::R`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@encres3`] module"]
    #[doc(alias = "ENCRES3")]
    pub type Encres3 = crate::Reg<encres3::Encres3Spec>;
    #[doc = "Encryption result word 3"]
    pub mod encres3 {
        #[doc = "Register `ENCRES3` reader"]
        pub type R = crate::R<Encres3Spec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        #[doc = "Encryption result word 3\n\nYou can [`read`](crate::Reg::read) this register and get [`encres3::R`](R). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct Encres3Spec;
        impl crate::RegisterSpec for Encres3Spec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`encres3::R`](R) reader structure"]
        impl crate::Readable for Encres3Spec {}
    }
    #[doc = "DECRES0 (r) register accessor: Decryption result word 0\n\nYou can [`read`](crate::Reg::read) this register and get [`decres0::R`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@decres0`] module"]
    #[doc(alias = "DECRES0")]
    pub type Decres0 = crate::Reg<decres0::Decres0Spec>;
    #[doc = "Decryption result word 0"]
    pub mod decres0 {
        #[doc = "Register `DECRES0` reader"]
        pub type R = crate::R<Decres0Spec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        #[doc = "Decryption result word 0\n\nYou can [`read`](crate::Reg::read) this register and get [`decres0::R`](R). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct Decres0Spec;
        impl crate::RegisterSpec for Decres0Spec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`decres0::R`](R) reader structure"]
        impl crate::Readable for Decres0Spec {}
    }
    #[doc = "DECRES1 (r) register accessor: Decryption result word 1\n\nYou can [`read`](crate::Reg::read) this register and get [`decres1::R`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@decres1`] module"]
    #[doc(alias = "DECRES1")]
    pub type Decres1 = crate::Reg<decres1::Decres1Spec>;
    #[doc = "Decryption result word 1"]
    pub mod decres1 {
        #[doc = "Register `DECRES1` reader"]
        pub type R = crate::R<Decres1Spec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        #[doc = "Decryption result word 1\n\nYou can [`read`](crate::Reg::read) this register and get [`decres1::R`](R). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct Decres1Spec;
        impl crate::RegisterSpec for Decres1Spec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`decres1::R`](R) reader structure"]
        impl crate::Readable for Decres1Spec {}
    }
    #[doc = "DECRES2 (r) register accessor: Decryption result word 2\n\nYou can [`read`](crate::Reg::read) this register and get [`decres2::R`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@decres2`] module"]
    #[doc(alias = "DECRES2")]
    pub type Decres2 = crate::Reg<decres2::Decres2Spec>;
    #[doc = "Decryption result word 2"]
    pub mod decres2 {
        #[doc = "Register `DECRES2` reader"]
        pub type R = crate::R<Decres2Spec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        #[doc = "Decryption result word 2\n\nYou can [`read`](crate::Reg::read) this register and get [`decres2::R`](R). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct Decres2Spec;
        impl crate::RegisterSpec for Decres2Spec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`decres2::R`](R) reader structure"]
        impl crate::Readable for Decres2Spec {}
    }
    #[doc = "DECRES3 (r) register accessor: Decryption result word 3\n\nYou can [`read`](crate::Reg::read) this register and get [`decres3::R`]. See [API](https://docs.rs/svd2rust/#read--modify--write-api).\n\nFor information about available fields see [`mod@decres3`] module"]
    #[doc(alias = "DECRES3")]
    pub type Decres3 = crate::Reg<decres3::Decres3Spec>;
    #[doc = "Decryption result word 3"]
    pub mod decres3 {
        #[doc = "Register `DECRES3` reader"]
        pub type R = crate::R<Decres3Spec>;
        impl core::fmt::Debug for R {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                write!(f, "{}", self.bits())
            }
        }
        #[doc = "Decryption result word 3\n\nYou can [`read`](crate::Reg::read) this register and get [`decres3::R`](R). See [API](https://docs.rs/svd2rust/#read--modify--write-api)."]
        pub struct Decres3Spec;
        impl crate::RegisterSpec for Decres3Spec {
            type Ux = u32;
        }
        #[doc = "`read()` method returns [`decres3::R`](R) reader structure"]
        impl crate::Readable for Decres3Spec {}
    }
}
#[doc = r" All the peripherals."]
#[allow(non_snake_case)]
#[non_exhaustive]
pub struct Peripherals {
    #[doc = "BASEBAND"]
    pub baseband: Baseband,
    #[doc = "RNG"]
    pub rng: Rng,
    #[doc = "CLOCK"]
    pub clock: Clock,
    #[doc = "IOMAP"]
    pub iomap: Iomap,
    #[doc = "TIMER0"]
    pub timer0: Timer0,
    #[doc = "TIMER1"]
    pub timer1: Timer1,
    #[doc = "TIMER2"]
    pub timer2: Timer2,
    #[doc = "TIMER3"]
    pub timer3: Timer3,
    #[doc = "TIMER4"]
    pub timer4: Timer4,
    #[doc = "TIMER5"]
    pub timer5: Timer5,
    #[doc = "PA"]
    pub pa: Pa,
    #[doc = "PB"]
    pub pb: Pb,
    #[doc = "PC"]
    pub pc: Pc,
    #[doc = "PD"]
    pub pd: Pd,
    #[doc = "PE"]
    pub pe: Pe,
    #[doc = "PF"]
    pub pf: Pf,
    #[doc = "PG"]
    pub pg: Pg,
    #[doc = "PH"]
    pub ph: Ph,
    #[doc = "SPI0"]
    pub spi0: Spi0,
    #[doc = "SPI1"]
    pub spi1: Spi1,
    #[doc = "SPI2"]
    pub spi2: Spi2,
    #[doc = "SPI3"]
    pub spi3: Spi3,
    #[doc = "UART0"]
    pub uart0: Uart0,
    #[doc = "UART1"]
    pub uart1: Uart1,
    #[doc = "UART2"]
    pub uart2: Uart2,
    #[doc = "ALNK0"]
    pub alnk0: Alnk0,
    #[doc = "DMA"]
    pub dma: Dma,
    #[doc = "DCP"]
    pub dcp: Dcp,
    #[doc = "FFT"]
    pub fft: Fft,
    #[doc = "AES"]
    pub aes: Aes,
}
impl Peripherals {
    #[doc = r" # Safety"]
    #[doc = r""]
    #[doc = r" The caller must record the claim before construction and exclude"]
    #[doc = r" competing use for the lifetime of every handle."]
    #[inline]
    pub(super) unsafe fn new_unchecked() -> Self {
        Peripherals {
            baseband: unsafe { Baseband::steal() },
            rng: unsafe { Rng::steal() },
            clock: unsafe { Clock::steal() },
            iomap: unsafe { Iomap::steal() },
            timer0: unsafe { Timer0::steal() },
            timer1: unsafe { Timer1::steal() },
            timer2: unsafe { Timer2::steal() },
            timer3: unsafe { Timer3::steal() },
            timer4: unsafe { Timer4::steal() },
            timer5: unsafe { Timer5::steal() },
            pa: unsafe { Pa::steal() },
            pb: unsafe { Pb::steal() },
            pc: unsafe { Pc::steal() },
            pd: unsafe { Pd::steal() },
            pe: unsafe { Pe::steal() },
            pf: unsafe { Pf::steal() },
            pg: unsafe { Pg::steal() },
            ph: unsafe { Ph::steal() },
            spi0: unsafe { Spi0::steal() },
            spi1: unsafe { Spi1::steal() },
            spi2: unsafe { Spi2::steal() },
            spi3: unsafe { Spi3::steal() },
            uart0: unsafe { Uart0::steal() },
            uart1: unsafe { Uart1::steal() },
            uart2: unsafe { Uart2::steal() },
            alnk0: unsafe { Alnk0::steal() },
            dma: unsafe { Dma::steal() },
            dcp: unsafe { Dcp::steal() },
            fft: unsafe { Fft::steal() },
            aes: unsafe { Aes::steal() },
        }
    }
}
