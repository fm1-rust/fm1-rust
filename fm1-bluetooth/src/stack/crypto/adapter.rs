//! Supply just the forward permutation to RustCrypto. CCM needs it for
//! both directions, including the CBC-MAC over the plaintext.

use cipher::{
    Block, BlockCipherEncBackend, BlockCipherEncClosure, BlockCipherEncrypt, BlockSizeUser, InOut,
    ParBlocksSizeUser,
    consts::{U1, U16},
};
use core::cell::{Cell, RefCell};

type Encrypt<'a> = dyn FnMut(&[u8; 16]) -> Option<[u8; 16]> + 'a;

/// RustCrypto takes shared references. Borrow the prepared key exclusively
/// for each synchronous call and latch the first failed block.
pub(super) struct Adapter<'a> {
    encrypt: RefCell<&'a mut Encrypt<'a>>,
    failed: Cell<bool>,
}

impl<'a> Adapter<'a> {
    pub(super) fn new(encrypt: &'a mut Encrypt<'a>) -> Self {
        Self {
            encrypt: RefCell::new(encrypt),
            failed: Cell::new(false),
        }
    }

    pub(super) fn finish(self, valid: bool) -> Option<bool> {
        (!self.failed.get()).then_some(valid)
    }
}

impl BlockSizeUser for Adapter<'_> {
    type BlockSize = U16;
}

impl ParBlocksSizeUser for Adapter<'_> {
    type ParBlocksSize = U1;
}

impl BlockCipherEncrypt for Adapter<'_> {
    fn encrypt_with_backend(&self, f: impl BlockCipherEncClosure<BlockSize = U16>) {
        f.call(self);
    }
}

impl BlockCipherEncBackend for Adapter<'_> {
    fn encrypt_block(&self, mut block: InOut<'_, '_, Block<Self>>) {
        if !self.failed.get() {
            if let Some(bytes) = self.encrypt.borrow_mut()(&block.clone_in().into()) {
                *block.get_out() = bytes.into();
                return;
            }
            self.failed.set(true);
        }
        // The trait cannot abort CCM. Initialize the remaining scratch
        // blocks without touching hardware. The caller wipes the output
        // and rejects even an apparent tag match when finish returns None.
        block.get_out().fill(0);
    }
}
