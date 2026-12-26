//! Supply just the forward permutation to RustCrypto. CCM needs it for
//! both directions, including the CBC-MAC over the plaintext.

use aes::{
    Aes128Enc,
    cipher::{
        Block, BlockCipherEncBackend, BlockCipherEncClosure, BlockCipherEncrypt, BlockSizeUser,
        InOut, ParBlocksSizeUser,
        consts::{U1, U16},
    },
};
use core::cell::{Cell, RefCell};
use fm1::bluetooth::aes::{Error, Prepared};

/// Private to a single packet. Only the driver holds the peripheral.
/// The cipher traits take shared references, so borrow it mutably for
/// the duration of each synchronous block operation.
pub(super) struct Adapter<'a> {
    key: RefCell<Prepared<'a>>,
    software: &'a Aes128Enc,
    fault: Cell<Option<Error>>,
}

impl<'a> Adapter<'a> {
    /// Both schedules must use the same session key.
    pub(super) fn new(key: Prepared<'a>, software: &'a Aes128Enc) -> Self {
        Self {
            key: RefCell::new(key),
            software,
            fault: Cell::new(None),
        }
    }

    pub(super) fn finish(self) -> Result<(), Error> {
        self.fault.into_inner().map_or(Ok(()), Err)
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
        if self.fault.get().is_none() {
            match self.key.borrow_mut().encrypt(&block.clone_in().into()) {
                Ok(bytes) => {
                    *block.get_out() = bytes.into();
                    return;
                }
                Err(e) => self.fault.set(Some(e)),
            }
        }
        // The trait has no error channel. Finish this block and any
        // remaining blocks in software without consulting the engine
        // again. The enclosing operation discards the packet
        // on the first hardware error, even if CCM reports success.
        self.software.encrypt_block_inout(block);
    }
}
