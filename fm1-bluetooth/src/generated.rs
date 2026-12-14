// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
// C2Rust 0.22.1 translation of the FM-1 BLE MIDI port. The stack and radio
// headers originated in Henri David's Optimist (3274ce5). The inputs came
// from fm1-base (a62027d) and its felucca-bsp submodule (135fe4b).
// See ../README.md for source links, changes, and copyright notices.

// Keep exceptions local to the C2Rust output while it is ported.
#![allow(nonstandard_style, unused, trivial_casts, trivial_numeric_casts)]
#![allow(unsafe_op_in_unsafe_fn, static_mut_refs)]
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::undocumented_unsafe_blocks
)]

unsafe extern "C" {
    fn fm1_ble_pairing_allowed() -> ::core::ffi::c_int;
    fn fm1_ble_compiler_barrier();
    fn fm1_ble_tx_peek(time_ms: *mut uint32_t) -> uint32_t;
    fn fm1_ble_tx_pop();
    fn fm1_ble_rx(packet: uint32_t, time_ms: uint16_t, last_ms: uint16_t);
    fn fm1_ble_link(connected: uint32_t, subscribed: uint32_t, initiating: uint32_t);
    fn fm1_ble_cpu1_active() -> uint32_t;
    fn fm1_ble_irq_save() -> uint32_t;
    fn fm1_set_icfg(saved: uint32_t);
    fn fm1_csync();
    fn isr_ble_event();
    fn isr_ble_rx();
}
pub type uint8_t = u8;
pub type uint16_t = u16;
pub type int16_t = i16;
pub type uint32_t = u32;
pub type int32_t = i32;
pub type uintptr_t = usize;
pub const BLE_CF_NEED_PAIR: C2RustUnnamed_24 = 8;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed {
    pub base: uint32_t,
    pub us: uint32_t,
    pub isr_t0: uint32_t,
    pub conn_t0: uint32_t,
    pub first_rx: uint8_t,
    pub c3_seen: uint8_t,
}
pub const HW_CONN: C2RustUnnamed_42 = 2;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_0 {
    pub state: uint8_t,
    pub r#gen: uint8_t,
    pub rx_next: uint8_t,
    pub rx_sn: uint8_t,
    pub rx_seen: uint8_t,
    pub rx_any: uint8_t,
    pub win_wide: uint8_t,
    pub upd: uint8_t,
    pub sca: uint8_t,
    pub interval: uint16_t,
    pub last_evt: uint16_t,
    pub wide_from: uint16_t,
    pub upd_instant: uint16_t,
    pub chm_instant: uint16_t,
    pub widening: uint16_t,
    pub u: ble_hw_conn_upd,
    pub chm: [uint8_t; 5],
    pub adv: ble_hw_adv,
    pub t_conn: uint8_t,
    pub tx_rec: [uint8_t; 2],
    pub tx_md: [uint8_t; 2],
    pub tx_at: [uint16_t; 2],
    pub t_us: uint32_t,
    pub scan_ch: uint8_t,
    pub scan_active: uint8_t,
    pub bo_count: uint8_t,
    pub bo_sent: uint8_t,
    pub bo_succ: uint8_t,
    pub bo_fail: uint8_t,
    pub bo_upper: uint16_t,
    pub scan_evts: uint32_t,
    pub master: uint8_t,
    pub init_hit: uint8_t,
    pub init_own_rand: uint8_t,
    pub init_peer_rand: uint8_t,
    pub init_own: [uint8_t; 6],
    pub init_peer: [uint8_t; 6],
    pub init_t_hit: uint32_t,
    pub init_t0: uint32_t,
    pub ic: ble_hw_conn,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ble_hw_conn {
    pub aa: uint32_t,
    pub crc_init: uint32_t,
    pub win_size: uint8_t,
    pub win_offset: uint16_t,
    pub interval: uint16_t,
    pub latency: uint16_t,
    pub timeout: uint16_t,
    pub chm: [uint8_t; 5],
    pub hop: uint8_t,
    pub sca: uint8_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ble_hw_adv {
    pub adv: *const uint8_t,
    pub adv_len: uint8_t,
    pub scan_rsp: *const uint8_t,
    pub scan_rsp_len: uint8_t,
    pub interval: uint16_t,
    pub channels: uint8_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ble_hw_conn_upd {
    pub win_size: uint8_t,
    pub win_offset: uint16_t,
    pub interval: uint16_t,
    pub latency: uint16_t,
    pub timeout: uint16_t,
    pub instant: uint16_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_1 {
    pub st: uint8_t,
    pub fail: uint8_t,
    pub code: uint8_t,
    pub enc_tried: uint8_t,
    pub pairing: uint8_t,
    pub encrypted: uint8_t,
    pub mitm: uint8_t,
    pub auth: uint8_t,
    pub leave: uint8_t,
    pub repair: uint8_t,
    pub prompted: uint8_t,
    pub gatt_after_keys: uint8_t,
    pub late_due: uint8_t,
    pub leave_t: uint32_t,
    pub peer: ble_peer,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ble_peer {
    pub addr: [uint8_t; 6],
    pub addr_rand: uint8_t,
    pub bonded: uint8_t,
    pub sec: uint8_t,
    pub ltk: [uint8_t; 16],
    pub rand: [uint8_t; 8],
    pub ediv: uint16_t,
}
pub const BLE_CF_NONE: C2RustUnnamed_24 = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ble_chmap {
    pub used: [uint8_t; 37],
    pub n: uint8_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ble_ccm {
    pub key: [uint8_t; 16],
    pub iv: [uint8_t; 8],
    pub ctr: uint32_t,
    pub ctr_hi: uint8_t,
    pub dir: uint8_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ble_midi_enc {
    pub buf: *mut uint8_t,
    pub cap: uint16_t,
    pub len: uint16_t,
    pub hi: uint8_t,
    pub lo: uint8_t,
    pub rs: uint8_t,
    pub sysex: uint8_t,
}
pub type ble_midi_sink =
    Option<unsafe extern "C" fn(*mut ::core::ffi::c_void, uint32_t, uint16_t) -> ()>;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ble_midi_dec {
    pub rs: uint8_t,
    pub need: uint8_t,
    pub got: uint8_t,
    pub d: [uint8_t; 2],
    pub cur: uint8_t,
    pub sysex: uint8_t,
    pub sx_n: uint8_t,
    pub sx: [uint8_t; 3],
}
pub type C2RustUnnamed_2 = ::core::ffi::c_uint;
pub const LL_MIN_USED_CHANNELS_IND: C2RustUnnamed_2 = 25;
pub const LL_PHY_UPDATE_IND: C2RustUnnamed_2 = 24;
pub const LL_PHY_RSP: C2RustUnnamed_2 = 23;
pub const LL_PHY_REQ: C2RustUnnamed_2 = 22;
pub const LL_LENGTH_RSP: C2RustUnnamed_2 = 21;
pub const LL_LENGTH_REQ: C2RustUnnamed_2 = 20;
pub const LL_PING_RSP: C2RustUnnamed_2 = 19;
pub const LL_PING_REQ: C2RustUnnamed_2 = 18;
pub const LL_REJECT_EXT_IND: C2RustUnnamed_2 = 17;
pub const LL_CONNECTION_PARAM_RSP: C2RustUnnamed_2 = 16;
pub const LL_CONNECTION_PARAM_REQ: C2RustUnnamed_2 = 15;
pub const LL_PERIPHERAL_FEATURE_REQ: C2RustUnnamed_2 = 14;
pub const LL_REJECT_IND: C2RustUnnamed_2 = 13;
pub const LL_VERSION_IND: C2RustUnnamed_2 = 12;
pub const LL_PAUSE_ENC_RSP: C2RustUnnamed_2 = 11;
pub const LL_PAUSE_ENC_REQ: C2RustUnnamed_2 = 10;
pub const LL_FEATURE_RSP: C2RustUnnamed_2 = 9;
pub const LL_FEATURE_REQ: C2RustUnnamed_2 = 8;
pub const LL_UNKNOWN_RSP: C2RustUnnamed_2 = 7;
pub const LL_START_ENC_RSP: C2RustUnnamed_2 = 6;
pub const LL_START_ENC_REQ: C2RustUnnamed_2 = 5;
pub const LL_ENC_RSP: C2RustUnnamed_2 = 4;
pub const LL_ENC_REQ: C2RustUnnamed_2 = 3;
pub const LL_TERMINATE_IND: C2RustUnnamed_2 = 2;
pub const LL_CHANNEL_MAP_IND: C2RustUnnamed_2 = 1;
pub const LL_CONNECTION_UPDATE_IND: C2RustUnnamed_2 = 0;
pub type C2RustUnnamed_3 = ::core::ffi::c_uint;
pub const BLE_ERR_CONN_FAILED: C2RustUnnamed_3 = 62;
pub const BLE_ERR_MIC_FAILURE: C2RustUnnamed_3 = 61;
pub const BLE_ERR_UNACCEPT_PARAMS: C2RustUnnamed_3 = 59;
pub const BLE_ERR_UNSPECIFIED: C2RustUnnamed_3 = 31;
pub const BLE_ERR_INSTANT_PASSED: C2RustUnnamed_3 = 40;
pub const BLE_ERR_LL_RSP_TIMEOUT: C2RustUnnamed_3 = 34;
pub const BLE_ERR_INVALID_LL_PARAMS: C2RustUnnamed_3 = 30;
pub const BLE_ERR_UNSUPP_REMOTE: C2RustUnnamed_3 = 26;
pub const BLE_ERR_LOCAL_HOST: C2RustUnnamed_3 = 22;
pub const BLE_ERR_REMOTE_USER: C2RustUnnamed_3 = 19;
pub const BLE_ERR_CONN_TIMEOUT: C2RustUnnamed_3 = 8;
pub const BLE_ERR_PIN_KEY_MISSING: C2RustUnnamed_3 = 6;
pub const BLE_ERR_UNKNOWN_CMD: C2RustUnnamed_3 = 1;
pub const FM1_BLE_STEP_ADV_STARTED: C2RustUnnamed_36 = 10;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_4 {
    pub now: uint32_t,
    pub irqs: uint32_t,
    pub prev: uint32_t,
    pub prev_irqs: uint32_t,
    pub op: uint32_t,
    pub gop: uint32_t,
    pub addr: uint32_t,
    pub prev_op: uint32_t,
    pub prev_gop: uint32_t,
    pub prev_addr: uint32_t,
    pub stop: uint32_t,
    pub prev_stop: uint32_t,
}
pub const HW_ADV: C2RustUnnamed_42 = 1;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ble_cb {
    pub anchor: uint16_t,
    pub bitoff: uint16_t,
    pub advidx: uint16_t,
    pub format: uint16_t,
    pub optcntl: uint16_t,
    pub bdaddr: [uint16_t; 2],
    pub txtog: uint16_t,
    pub rxtog: uint16_t,
    pub txptr: [uint16_t; 2],
    pub txahdr: [uint16_t; 2],
    pub txdhdr: [uint16_t; 2],
    pub rxptr: [uint16_t; 2],
    pub wincntl: [uint16_t; 2],
    pub rxahdr: [uint16_t; 2],
    pub rxdhdr: [uint16_t; 2],
    pub chmap: [uint16_t; 3],
    pub lastchmap: uint16_t,
    pub rxmaxbuf: uint16_t,
    pub rxstat: [uint16_t; 2],
    pub filtercntl: uint16_t,
    pub whitelist: [uint16_t; 3],
    pub crcword: [uint16_t; 2],
    pub widen: [uint16_t; 2],
    pub targetadr: [uint16_t; 3],
    pub localadr: [uint16_t; 3],
    pub evtcount: uint16_t,
    pub rxbit: uint16_t,
    pub ifscnt: uint16_t,
    pub rfpriostat: uint16_t,
    pub rfpriocntl: uint16_t,
    pub intframe: uint16_t,
    pub txbufcntl: [uint8_t; 2],
    pub rxbufcntl: [uint8_t; 2],
    pub frq_idx0: [uint8_t; 40],
    pub frq_idx1: [uint8_t; 40],
    pub frq_tbl0: [uint8_t; 40],
    pub frq_tbl1: [uint8_t; 40],
    pub ext: [uint16_t; 5],
    pub wincntl2: uint16_t,
    pub ext2: [uint16_t; 3],
    pub unused: [uint16_t; 3],
    pub tx_pwer: uint32_t,
    pub rx_gain0: uint32_t,
    pub tx_set: uint32_t,
    pub rx_set: uint32_t,
    pub pll_comp: uint32_t,
    pub mdm_set: uint32_t,
    pub rssi: [uint16_t; 4],
    pub anl_out: uint32_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ble_bb {
    pub inst: [uint16_t; 8],
    pub sw: [uint8_t; 48],
    pub cb: ble_cb,
    pub rx: [C2RustUnnamed_6; 2],
    pub tx: [C2RustUnnamed_5; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_5 {
    pub buf: [uint8_t; 276],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_6 {
    pub buf: [uint8_t; 284],
}
#[derive(Copy, Clone)]
#[repr(C, align(32))]
pub struct ble_bb_storage(pub ble_bb_storage_Inner);
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ble_bb_storage_Inner {
    pub block: ble_bb,
}
#[allow(dead_code, non_upper_case_globals)]
const ble_bb_storage_PADDING: usize =
    ::core::mem::size_of::<ble_bb_storage>() - ::core::mem::size_of::<ble_bb_storage_Inner>();
pub const FM1_BLE_STEP_ADV_PROG: C2RustUnnamed_36 = 9;
pub const FM1_BLE_STEP_LINK_OPEN: C2RustUnnamed_36 = 8;
pub const BDS_OPEN: C2RustUnnamed_19 = 4;
pub const FM1_BLE_STEP_LINK_STOP: C2RustUnnamed_36 = 7;
pub const LL_ADV: C2RustUnnamed_21 = 1;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_7 {
    pub state: uint8_t,
    pub enabled: uint8_t,
    pub addr_rand: uint8_t,
    pub scan_want: uint8_t,
    pub addr: [uint8_t; 6],
    pub adv: [uint8_t; 39],
    pub adv_len: uint8_t,
    pub sr: [uint8_t; 39],
    pub sr_len: uint8_t,
    pub interval: uint16_t,
    pub timeout: uint16_t,
    pub last_evt: uint16_t,
    pub win_size: uint8_t,
    pub established: uint8_t,
    pub chm: [uint8_t; 5],
    pub win_offset: uint16_t,
    pub t_start: uint32_t,
    pub t_rx: uint32_t,
    pub max_tx: uint8_t,
    pub max_rx: uint8_t,
    pub peer_len: [uint16_t; 4],
    pub peer_feat: uint8_t,
    pub feat_known: uint8_t,
    pub ver_sent: uint8_t,
    pub len_done: uint8_t,
    pub peer: [uint8_t; 6],
    pub peer_rand: uint8_t,
    pub central: uint8_t,
    pub upd_pending: uint8_t,
    pub chm_pending: uint8_t,
    pub upd: ble_hw_conn_upd,
    pub new_chm: [uint8_t; 5],
    pub chm_instant: uint16_t,
    pub lproc: uint8_t,
    pub rproc: uint8_t,
    pub lproc_t: uint32_t,
    pub rproc_t: uint32_t,
    pub term_rx: uint8_t,
    pub term_reason: uint8_t,
    pub handed: uint8_t,
    pub acked: uint8_t,
    pub term_seq: uint8_t,
    pub term_out: uint8_t,
    pub ctrl: [[uint8_t; 24]; 4],
    pub ctrl_len: [uint8_t; 4],
    pub ctrl_rd: uint8_t,
    pub ctrl_n: uint8_t,
    pub ring: [uint8_t; 1024],
    pub wr: uint32_t,
    pub rd: uint32_t,
    pub off: uint32_t,
    pub enc_rx: uint8_t,
    pub enc_tx: uint8_t,
    pub tx_paused: uint8_t,
    pub ccm_rx: ble_ccm,
    pub ccm_tx: ble_ccm,
    pub rxbuf: [uint8_t; 255],
}
pub const P_TERM: C2RustUnnamed_22 = 3;
pub const LL_CONN: C2RustUnnamed_21 = 2;
pub const LL_OFF: C2RustUnnamed_21 = 0;
pub const HW_OFF: C2RustUnnamed_42 = 0;
pub const BDS_INIT: C2RustUnnamed_19 = 2;
pub const LL_INIT: C2RustUnnamed_21 = 4;
pub const BDS_SCAN: C2RustUnnamed_19 = 1;
pub const LL_SCAN: C2RustUnnamed_21 = 3;
pub const BDS_ADV: C2RustUnnamed_19 = 0;
pub const BDS_CONN: C2RustUnnamed_19 = 3;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ble_hw_scan {
    pub interval: uint16_t,
    pub window: uint16_t,
    pub active: uint8_t,
    pub own_rand: uint8_t,
    pub own: *const uint8_t,
}
pub const HW_SCAN: C2RustUnnamed_42 = 3;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_8 {
    pub pdu: [[uint8_t; 39]; 16],
    pub len: [uint8_t; 16],
    pub rssi: [uint16_t; 16],
    pub w: uint32_t,
    pub r: uint32_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ble_hw_init {
    pub interval: uint16_t,
    pub window: uint16_t,
    pub cind: *const uint8_t,
    pub conn: ble_hw_conn,
}
pub const HW_INIT: C2RustUnnamed_42 = 4;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_9 {
    pub cind: [uint8_t; 36],
    pub c: ble_hw_conn,
    pub peer: [uint8_t; 6],
    pub peer_rand: uint8_t,
    pub upd_want: uint8_t,
    pub upd_interval: uint16_t,
    pub upd_timeout: uint16_t,
    pub enc_want: uint8_t,
    pub ltk: [uint8_t; 16],
    pub rand: [uint8_t; 8],
    pub skdm: [uint8_t; 8],
    pub ivm: [uint8_t; 4],
    pub ediv: uint16_t,
    pub pausing: uint8_t,
    pub held: [uint8_t; 27],
    pub held_n: uint8_t,
}
pub const UPD_CONN: C2RustUnnamed_43 = 1;
pub const P_UPD: C2RustUnnamed_22 = 4;
pub const P_NONE: C2RustUnnamed_22 = 0;
pub const UPD_CHM: C2RustUnnamed_43 = 2;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_10 {
    pub mtu: uint16_t,
    pub ccc_sc: uint8_t,
    pub ccc_midi: uint8_t,
    pub sc_due: uint8_t,
    pub ind_wait: uint8_t,
    pub enc: ble_midi_enc,
    pub dec: ble_midi_dec,
    pub buf: [uint8_t; 247],
    pub dyn_0: [uint8_t; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_11 {
    pub st: uint8_t,
    pub wait_sec: uint8_t,
    pub due: uint8_t,
    pub late_n: uint8_t,
    pub late_at: uint32_t,
    pub req: [uint8_t; 23],
    pub req_n: uint8_t,
    pub t_req: uint32_t,
    pub svc_s: uint16_t,
    pub svc_e: uint16_t,
    pub val: uint16_t,
    pub end: uint16_t,
    pub cccd: uint16_t,
    pub next: uint16_t,
}
pub const G_READY: C2RustUnnamed_34 = 7;
pub const L2CAP_CID_ATT: C2RustUnnamed_25 = 4;
pub const G_MTU: C2RustUnnamed_34 = 1;
pub const BLE_CS_SETUP: C2RustUnnamed_23 = 2;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_12 {
    pub st: uint8_t,
    pub key_size: uint8_t,
    pub bond: uint8_t,
    pub ours: uint8_t,
    pub theirs: uint8_t,
    pub preq: [uint8_t; 7],
    pub pres: [uint8_t; 7],
    pub mconf: [uint8_t; 16],
    pub srand: [uint8_t; 16],
    pub stk: [uint8_t; 16],
    pub irk: [uint8_t; 16],
    pub has_irk: uint8_t,
    pub init: uint8_t,
    pub mrand: [uint8_t; 16],
    pub tk: [uint8_t; 16],
    pub mitm: uint8_t,
    pub auth: uint8_t,
    pub t0: uint32_t,
    pub keys: ble_keys,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ble_keys {
    pub has: uint8_t,
    pub ltk: [uint8_t; 16],
    pub rand: [uint8_t; 8],
    pub ediv: uint16_t,
    pub irk: [uint8_t; 16],
    pub id: [uint8_t; 6],
    pub id_rand: uint8_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_13 {
    pub rx: [uint8_t; 251],
    pub have: uint16_t,
    pub need: uint16_t,
    pub skip: uint16_t,
    pub sig_id: uint8_t,
    pub fast: uint8_t,
    pub audio: uint8_t,
    pub slow: uint8_t,
    pub asked: uint8_t,
    pub ask_us: uint32_t,
}
pub const BLE_CS_IDLE: C2RustUnnamed_23 = 0;
pub const BLE_CF_KEY: C2RustUnnamed_24 = 7;
pub const BLE_CF_LOST: C2RustUnnamed_24 = 1;
pub const BLE_CS_READY: C2RustUnnamed_23 = 3;
pub const S_IDLE: C2RustUnnamed_28 = 0;
pub const S_KEYS: C2RustUnnamed_28 = 4;
pub const SMP_SIGN_INFO: C2RustUnnamed_26 = 10;
pub const SMP_ID_ADDR: C2RustUnnamed_26 = 9;
pub const SMP_MASTER_ID: C2RustUnnamed_26 = 7;
pub const SMP_ID_INFO: C2RustUnnamed_26 = 8;
pub const SMP_FAILED: C2RustUnnamed_26 = 5;
pub const S_ENC: C2RustUnnamed_28 = 3;
pub const L2CAP_CID_SMP: C2RustUnnamed_25 = 6;
pub const SMP_RANDOM: C2RustUnnamed_26 = 4;
pub const SMP_E_CONFIRM: C2RustUnnamed_27 = 4;
pub const S_RANDOM: C2RustUnnamed_28 = 2;
pub const SMP_CONFIRM: C2RustUnnamed_26 = 3;
pub const SMP_E_UNSPEC: C2RustUnnamed_27 = 8;
pub const S_CONFIRM: C2RustUnnamed_28 = 1;
pub const SMP_PAIR_RSP: C2RustUnnamed_26 = 2;
pub const SMP_E_KEY_SIZE: C2RustUnnamed_27 = 6;
pub const SMP_PAIR_REQ: C2RustUnnamed_26 = 1;
pub const SMP_E_INVALID: C2RustUnnamed_27 = 10;
pub const SMP_E_CMD: C2RustUnnamed_27 = 7;
pub const SMP_SEC_REQ: C2RustUnnamed_26 = 11;
pub const BLE_CF_PAIRING: C2RustUnnamed_24 = 3;
pub const BLE_CF_AUTH: C2RustUnnamed_24 = 4;
pub const BLE_CF_NEED_MITM: C2RustUnnamed_24 = 6;
pub const SMP_ENC_INFO: C2RustUnnamed_26 = 6;
pub const I_KEYS: C2RustUnnamed_29 = 14;
pub const I_ENC: C2RustUnnamed_29 = 13;
pub const I_RANDOM: C2RustUnnamed_29 = 12;
pub const I_CONFIRM: C2RustUnnamed_29 = 11;
pub const IO_KEYBOARD_DISPLAY: C2RustUnnamed_30 = 4;
pub const IO_KEYBOARD_ONLY: C2RustUnnamed_30 = 2;
pub const SMP_E_AUTH_REQ: C2RustUnnamed_27 = 3;
pub const I_RSP: C2RustUnnamed_29 = 10;
pub const IO_DISPLAY_ONLY: C2RustUnnamed_30 = 0;
pub const SMP_E_NOT_SUPP: C2RustUnnamed_27 = 5;
pub const L2CAP_CID_SIG: C2RustUnnamed_25 = 5;
pub const ATT_ERR_PDU: C2RustUnnamed_33 = 4;
pub const ATT_ERR_NOT_SUPP: C2RustUnnamed_33 = 6;
pub const H_SC_CCC: C2RustUnnamed_31 = 11;
pub const ATT_ERR_VAL_LEN: C2RustUnnamed_33 = 13;
pub const H_MIDI_IO: C2RustUnnamed_31 = 14;
pub const ATT_ERR_AUTHEN: C2RustUnnamed_33 = 5;
pub const H_MIDI_CCC: C2RustUnnamed_31 = 15;
pub const ATT_ERR_WRITE: C2RustUnnamed_33 = 3;
pub const A_W: C2RustUnnamed_32 = 2;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_14 {
    pub type_0: uint16_t,
    pub flags: uint8_t,
    pub len: uint8_t,
    pub val: *const uint8_t,
}
pub const A_R: C2RustUnnamed_32 = 1;
pub const A_128: C2RustUnnamed_32 = 8;
pub const A_SVC: C2RustUnnamed_32 = 4;
pub const H_SC: C2RustUnnamed_31 = 10;
pub const H_PPCP: C2RustUnnamed_31 = 7;
pub const H_APP: C2RustUnnamed_31 = 5;
pub const H_NAME: C2RustUnnamed_31 = 3;
pub const ATT_ERR_HANDLE: C2RustUnnamed_33 = 1;
pub const H_LAST: C2RustUnnamed_31 = 15;
pub const ATT_ERR_OFFSET: C2RustUnnamed_33 = 7;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_15 {
    pub s: [::core::ffi::c_char; 29],
    pub n: uint8_t,
}
pub const ATT_ERR_READ: C2RustUnnamed_33 = 2;
pub const ATT_ERR_NOT_FOUND: C2RustUnnamed_33 = 10;
pub const ATT_ERR_GROUP: C2RustUnnamed_33 = 16;
pub const G_CCCD: C2RustUnnamed_34 = 6;
pub const G_DSC: C2RustUnnamed_34 = 5;
pub const BLE_CF_NO_MIDI: C2RustUnnamed_24 = 2;
pub const G_FAIL: C2RustUnnamed_34 = 8;
pub const G_CHR: C2RustUnnamed_34 = 4;
pub const BLE_CF_GATT: C2RustUnnamed_24 = 5;
pub const G_SVC_GRP: C2RustUnnamed_34 = 3;
pub const G_SVC: C2RustUnnamed_34 = 2;
pub const GE_NOT_FOUND: C2RustUnnamed_35 = 10;
pub const GE_NOT_SUPP: C2RustUnnamed_35 = 6;
pub const GE_ENC: C2RustUnnamed_35 = 15;
pub const GE_KEY_SIZE: C2RustUnnamed_35 = 12;
pub const GE_AUTHEN: C2RustUnnamed_35 = 5;
pub const G_IDLE: C2RustUnnamed_34 = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_16 {
    pub valid: uint8_t,
    pub rand: [uint8_t; 8],
    pub ltk: [uint8_t; 16],
    pub ediv: uint16_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ble_hw_stats {
    pub events: uint32_t,
    pub rx: uint32_t,
    pub rx_repeat: uint32_t,
    pub rx_error: uint32_t,
    pub tx: uint32_t,
    pub acked: uint32_t,
    pub connects: uint32_t,
    pub late_instant: uint32_t,
    pub isr_max_ticks: uint32_t,
}
pub const BDR_OK: C2RustUnnamed_18 = 0;
pub const BDR_AA: C2RustUnnamed_18 = 10;
pub const BDR_CHM: C2RustUnnamed_18 = 9;
pub const BDR_HOP: C2RustUnnamed_18 = 8;
pub const BDR_WINOFF: C2RustUnnamed_18 = 7;
pub const BDR_WINSIZE: C2RustUnnamed_18 = 6;
pub const BDR_PARAMS: C2RustUnnamed_18 = 5;
pub const BDR_ADVA: C2RustUnnamed_18 = 4;
pub const BDR_RXADD: C2RustUnnamed_18 = 3;
pub const BDR_FORMAT: C2RustUnnamed_18 = 2;
pub const BDR_NOT_ADV: C2RustUnnamed_18 = 1;
pub const P_ENC: C2RustUnnamed_22 = 6;
pub const P_LEN: C2RustUnnamed_22 = 2;
pub const P_FEAT: C2RustUnnamed_22 = 1;
pub const BDC_PROTOCOL: C2RustUnnamed_20 = 5;
pub const BDC_PEER: C2RustUnnamed_20 = 1;
pub const BDC_ESTABLISH: C2RustUnnamed_20 = 3;
pub const BDC_SUPERVISION: C2RustUnnamed_20 = 2;
pub const P_PHY: C2RustUnnamed_22 = 5;
pub const P_VER: C2RustUnnamed_22 = 7;
pub const BDC_LOCAL: C2RustUnnamed_20 = 0;
pub const BDC_PROC_TIMEOUT: C2RustUnnamed_20 = 4;
pub const BDC_TERM_UNACKED: C2RustUnnamed_20 = 6;
pub type C2RustUnnamed_17 = ::core::ffi::c_uint;
pub const BDF_TOG_CUR: C2RustUnnamed_17 = 4;
pub const BDF_TOG_PREV: C2RustUnnamed_17 = 3;
pub const BDF_CNTL_OTHER: C2RustUnnamed_17 = 2;
pub const BDF_CNTL: C2RustUnnamed_17 = 1;
pub const BDF_NONE: C2RustUnnamed_17 = 0;
pub type C2RustUnnamed_18 = ::core::ffi::c_uint;
pub type C2RustUnnamed_19 = ::core::ffi::c_uint;
pub const BDS_COUNT: C2RustUnnamed_19 = 5;
pub type C2RustUnnamed_20 = ::core::ffi::c_uint;
pub type C2RustUnnamed_21 = ::core::ffi::c_uint;
pub type C2RustUnnamed_22 = ::core::ffi::c_uint;
pub type C2RustUnnamed_23 = ::core::ffi::c_uint;
pub const BLE_CS_CONNECTING: C2RustUnnamed_23 = 1;
pub type C2RustUnnamed_24 = ::core::ffi::c_uint;
pub type C2RustUnnamed_25 = ::core::ffi::c_uint;
pub type C2RustUnnamed_26 = ::core::ffi::c_uint;
pub type C2RustUnnamed_27 = ::core::ffi::c_uint;
pub type C2RustUnnamed_28 = ::core::ffi::c_uint;
pub type C2RustUnnamed_29 = ::core::ffi::c_uint;
pub type C2RustUnnamed_30 = ::core::ffi::c_uint;
pub type C2RustUnnamed_31 = ::core::ffi::c_uint;
pub const H_MIDI_D: C2RustUnnamed_31 = 13;
pub const H_MIDI: C2RustUnnamed_31 = 12;
pub const H_SC_D: C2RustUnnamed_31 = 9;
pub const H_GATT: C2RustUnnamed_31 = 8;
pub const H_PPCP_D: C2RustUnnamed_31 = 6;
pub const H_APP_D: C2RustUnnamed_31 = 4;
pub const H_NAME_D: C2RustUnnamed_31 = 2;
pub const H_GAP: C2RustUnnamed_31 = 1;
pub type C2RustUnnamed_32 = ::core::ffi::c_uint;
pub type C2RustUnnamed_33 = ::core::ffi::c_uint;
pub type C2RustUnnamed_34 = ::core::ffi::c_uint;
pub type C2RustUnnamed_35 = ::core::ffi::c_uint;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ble_rf_trims {
    pub x106: [uint8_t; 2],
    pub x107: [uint8_t; 7],
    pub x108: [uint8_t; 20],
    pub x187: [uint8_t; 68],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct fm1_ble_rf_stat {
    pub ops: uint32_t,
    pub bbp_timeouts: uint32_t,
    pub spi_timeouts: uint32_t,
    pub lut_words: uint32_t,
    pub trims: uint32_t,
    pub skipped: uint32_t,
    pub delay_us: uint32_t,
    pub sections: uint32_t,
    pub scan_result: uint32_t,
    pub group_op: uint32_t,
    pub ran: uint8_t,
    pub scan_found: uint8_t,
    pub scan_band: uint8_t,
    pub scan_steps: uint8_t,
    pub bad_op: uint8_t,
    pub burst: uint8_t,
    pub section: uint8_t,
}
pub type C2RustUnnamed_36 = ::core::ffi::c_uint;
pub const FM1_BLE_STEP_SET_OFF: C2RustUnnamed_36 = 13;
pub const FM1_BLE_STEP_RUNNING: C2RustUnnamed_36 = 12;
pub const FM1_BLE_STEP_IRQS_ON: C2RustUnnamed_36 = 11;
pub const FM1_BLE_STEP_ENABLE: C2RustUnnamed_36 = 6;
pub const FM1_BLE_STEP_STARTED: C2RustUnnamed_36 = 5;
pub const FM1_BLE_STEP_BB_INIT: C2RustUnnamed_36 = 4;
pub const FM1_BLE_STEP_RF_INIT: C2RustUnnamed_36 = 3;
pub const FM1_BLE_STEP_STACK_INIT: C2RustUnnamed_36 = 2;
pub const FM1_BLE_STEP_SET_ON: C2RustUnnamed_36 = 1;
pub const FM1_BLE_STEP_NONE: C2RustUnnamed_36 = 0;
pub type C2RustUnnamed_37 = ::core::ffi::c_int;
pub const FM1_RF_CAL_E_RXDC: C2RustUnnamed_37 = -5;
pub const FM1_RF_CAL_E_TXIQ: C2RustUnnamed_37 = -4;
pub const FM1_RF_CAL_E_TXLO: C2RustUnnamed_37 = -3;
pub const FM1_RF_CAL_E_FILTER: C2RustUnnamed_37 = -2;
pub const FM1_RF_CAL_E_MIDBANK: C2RustUnnamed_37 = -1;
pub const FM1_RF_CAL_OK: C2RustUnnamed_37 = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct fm1_rf_cal {
    pub limit: [uint8_t; 48],
    pub top: uint8_t,
    pub mid: uint8_t,
    pub mid_found: uint8_t,
    pub bank121: uint8_t,
    pub flt: [uint8_t; 3],
    pub txlo_i: uint8_t,
    pub txlo_q: uint8_t,
    pub abort: uint8_t,
    pub rx_dc: [[uint16_t; 2]; 4],
    pub tx: [int32_t; 6],
    pub us_scan: uint32_t,
    pub us_filter: uint32_t,
    pub us_txlo: uint32_t,
    pub us_txiq: uint32_t,
    pub us_rxdc: uint32_t,
    pub us_total: uint32_t,
    pub to_filter: uint32_t,
    pub to_dem: uint32_t,
    pub bbp_timeouts: uint32_t,
    pub dem_reads: uint32_t,
    pub err: int32_t,
}
pub type C2RustUnnamed_38 = ::core::ffi::c_uint;
pub const FM1_RFC_F_RXC: C2RustUnnamed_38 = 5;
pub const FM1_RFC_F_TXC: C2RustUnnamed_38 = 4;
pub const FM1_RFC_F_T: C2RustUnnamed_38 = 3;
pub const FM1_RFC_F_R: C2RustUnnamed_38 = 2;
pub const FM1_RFC_F_RX: C2RustUnnamed_38 = 1;
pub const FM1_RFC_F_A: C2RustUnnamed_38 = 0;
pub type C2RustUnnamed_39 = ::core::ffi::c_uint;
pub const FM1_RFC_TX_QDC: C2RustUnnamed_39 = 5;
pub const FM1_RFC_TX_IDC: C2RustUnnamed_39 = 4;
pub const FM1_RFC_TX_QP: C2RustUnnamed_39 = 3;
pub const FM1_RFC_TX_QG: C2RustUnnamed_39 = 2;
pub const FM1_RFC_TX_IP: C2RustUnnamed_39 = 1;
pub const FM1_RFC_TX_IG: C2RustUnnamed_39 = 0;
pub type C2RustUnnamed_40 = ::core::ffi::c_uint;
pub const FM1_IRQ_BLE_EVENT: C2RustUnnamed_40 = 45;
pub const FM1_IRQ_BLE_RX: C2RustUnnamed_40 = 29;
#[derive(Copy, Clone)]
#[repr(C, align(32))]
pub struct ble_pll_storage(pub ble_pll_storage_Inner);
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ble_pll_storage_Inner {
    pub words: [uint32_t; 243],
}
#[allow(dead_code, non_upper_case_globals)]
const ble_pll_storage_PADDING: usize =
    ::core::mem::size_of::<ble_pll_storage>() - ::core::mem::size_of::<ble_pll_storage_Inner>();
#[derive(Copy, Clone)]
#[repr(C)]
pub struct hw_adv_pdu {
    pub pdu: *mut uint8_t,
    pub type_0: uint8_t,
    pub len: uint8_t,
    pub layout: uint8_t,
}
pub type C2RustUnnamed_41 = ::core::ffi::c_uint;
pub const RFS_LE_BR: C2RustUnnamed_41 = 4;
pub const RFS_LE_BLE: C2RustUnnamed_41 = 2;
pub const RFS_RF: C2RustUnnamed_41 = 1;
pub type C2RustUnnamed_42 = ::core::ffi::c_uint;
pub type C2RustUnnamed_43 = ::core::ffi::c_uint;
unsafe extern "C" fn ble_chmap_has(mut chm: *const uint8_t, mut ch: uint8_t) -> ::core::ffi::c_int {
    return ((ch as ::core::ffi::c_uint) < 37 as ::core::ffi::c_uint
        && (*chm.offset((ch as ::core::ffi::c_int >> 3 as ::core::ffi::c_int) as isize)
            as ::core::ffi::c_int
            >> (ch as ::core::ffi::c_uint & 7 as ::core::ffi::c_uint))
            as ::core::ffi::c_uint
            & 1 as ::core::ffi::c_uint
            != 0) as ::core::ffi::c_int;
}
unsafe extern "C" fn ble_chmap_set(
    mut m: *mut ble_chmap,
    mut chm: *const uint8_t,
) -> ::core::ffi::c_int {
    let mut ch: uint8_t = 0;
    (*m).n = 0 as uint8_t;
    ch = 0 as uint8_t;
    while (ch as ::core::ffi::c_uint) < 37 as ::core::ffi::c_uint {
        if ble_chmap_has(chm, ch) != 0 {
            let fresh0 = (*m).n;
            (*m).n = (*m).n.wrapping_add(1);
            (*m).used[fresh0 as usize] = ch;
        }
        ch = ch.wrapping_add(1);
    }
    return ((*m).n as ::core::ffi::c_uint >= 2 as ::core::ffi::c_uint) as ::core::ffi::c_int;
}
unsafe extern "C" fn ble_aa_valid(mut aa: uint32_t) -> ::core::ffi::c_int {
    let mut i: uint32_t = 0;
    let mut run: uint32_t = 1 as uint32_t;
    let mut trans: uint32_t = 0 as uint32_t;
    let mut d: uint32_t = aa ^ 0x8e89bed6 as uint32_t;
    if aa == 0x8e89bed6 as uint32_t || d & d.wrapping_sub(1 as uint32_t) == 0 {
        return 0 as ::core::ffi::c_int;
    }
    if aa & 0xff as uint32_t == aa >> 8 as ::core::ffi::c_int & 0xff as uint32_t
        && aa & 0xff as uint32_t == aa >> 16 as ::core::ffi::c_int & 0xff as uint32_t
        && aa & 0xff as uint32_t == aa >> 24 as ::core::ffi::c_int
    {
        return 0 as ::core::ffi::c_int;
    }
    i = 1 as uint32_t;
    while i < 32 as uint32_t {
        if (aa >> i ^ aa >> i.wrapping_sub(1 as uint32_t)) & 1 as uint32_t != 0 {
            trans = trans.wrapping_add(1);
            run = 1 as uint32_t;
        } else {
            run = run.wrapping_add(1);
            if run > 6 as uint32_t {
                return 0 as ::core::ffi::c_int;
            }
        }
        i = i.wrapping_add(1);
    }
    if trans > 24 as uint32_t {
        return 0 as ::core::ffi::c_int;
    }
    i = 27 as uint32_t;
    trans = 0 as uint32_t;
    while i < 32 as uint32_t {
        trans = (trans as ::core::ffi::c_uint).wrapping_add(
            ((aa >> i ^ aa >> i.wrapping_sub(1 as uint32_t)) & 1 as uint32_t)
                as ::core::ffi::c_uint,
        ) as uint32_t as uint32_t;
        i = i.wrapping_add(1);
    }
    return (trans >= 2 as uint32_t) as ::core::ffi::c_int;
}
#[inline]
unsafe extern "C" fn ble_rd16(mut p: *const uint8_t) -> uint16_t {
    return (*p.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
        | (*p.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_int)
            << 8 as ::core::ffi::c_int) as uint16_t;
}
#[inline]
unsafe extern "C" fn ble_rd24(mut p: *const uint8_t) -> uint32_t {
    return *p.offset(0 as ::core::ffi::c_int as isize) as uint32_t
        | (*p.offset(1 as ::core::ffi::c_int as isize) as uint32_t) << 8 as ::core::ffi::c_int
        | (*p.offset(2 as ::core::ffi::c_int as isize) as uint32_t) << 16 as ::core::ffi::c_int;
}
#[inline]
unsafe extern "C" fn ble_rd32(mut p: *const uint8_t) -> uint32_t {
    return ble_rd24(p)
        | (*p.offset(3 as ::core::ffi::c_int as isize) as uint32_t) << 24 as ::core::ffi::c_int;
}
#[inline]
unsafe extern "C" fn ble_wr16(mut p: *mut uint8_t, mut v: uint32_t) {
    *p.offset(0 as ::core::ffi::c_int as isize) = v as uint8_t;
    *p.offset(1 as ::core::ffi::c_int as isize) = (v >> 8 as ::core::ffi::c_int) as uint8_t;
}
#[inline]
unsafe extern "C" fn ble_cpy(mut d: *mut uint8_t, mut s: *const uint8_t, mut n: uint32_t) {
    loop {
        let fresh1 = n;
        n = n.wrapping_sub(1);
        if !(fresh1 != 0) {
            break;
        }
        let fresh2 = s;
        s = s.offset(1);
        let fresh3 = d;
        d = d.offset(1);
        *fresh3 = *fresh2;
    }
}
#[inline]
unsafe extern "C" fn ble_zero(mut d: *mut uint8_t, mut n: uint32_t) {
    loop {
        let fresh8 = n;
        n = n.wrapping_sub(1);
        if !(fresh8 != 0) {
            break;
        }
        let fresh9 = d;
        d = d.offset(1);
        *fresh9 = 0 as uint8_t;
    }
}
#[inline]
unsafe extern "C" fn ble_eq(
    mut a: *const uint8_t,
    mut b: *const uint8_t,
    mut n: uint32_t,
) -> ::core::ffi::c_int {
    loop {
        let fresh5 = n;
        n = n.wrapping_sub(1);
        if !(fresh5 != 0) {
            break;
        }
        let fresh6 = a;
        a = a.offset(1);
        let fresh7 = b;
        b = b.offset(1);
        if *fresh6 as ::core::ffi::c_int != *fresh7 as ::core::ffi::c_int {
            return 0 as ::core::ffi::c_int;
        }
    }
    return 1 as ::core::ffi::c_int;
}
#[inline]
unsafe extern "C" fn ble_min(mut a: uint32_t, mut b: uint32_t) -> uint32_t {
    return if a < b { a } else { b };
}
static mut ble_sbox: [uint8_t; 256] = [
    0x63 as ::core::ffi::c_int as uint8_t,
    0x7c as ::core::ffi::c_int as uint8_t,
    0x77 as ::core::ffi::c_int as uint8_t,
    0x7b as ::core::ffi::c_int as uint8_t,
    0xf2 as ::core::ffi::c_int as uint8_t,
    0x6b as ::core::ffi::c_int as uint8_t,
    0x6f as ::core::ffi::c_int as uint8_t,
    0xc5 as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x67 as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0xfe as ::core::ffi::c_int as uint8_t,
    0xd7 as ::core::ffi::c_int as uint8_t,
    0xab as ::core::ffi::c_int as uint8_t,
    0x76 as ::core::ffi::c_int as uint8_t,
    0xca as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0xc9 as ::core::ffi::c_int as uint8_t,
    0x7d as ::core::ffi::c_int as uint8_t,
    0xfa as ::core::ffi::c_int as uint8_t,
    0x59 as ::core::ffi::c_int as uint8_t,
    0x47 as ::core::ffi::c_int as uint8_t,
    0xf0 as ::core::ffi::c_int as uint8_t,
    0xad as ::core::ffi::c_int as uint8_t,
    0xd4 as ::core::ffi::c_int as uint8_t,
    0xa2 as ::core::ffi::c_int as uint8_t,
    0xaf as ::core::ffi::c_int as uint8_t,
    0x9c as ::core::ffi::c_int as uint8_t,
    0xa4 as ::core::ffi::c_int as uint8_t,
    0x72 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0xb7 as ::core::ffi::c_int as uint8_t,
    0xfd as ::core::ffi::c_int as uint8_t,
    0x93 as ::core::ffi::c_int as uint8_t,
    0x26 as ::core::ffi::c_int as uint8_t,
    0x36 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0xf7 as ::core::ffi::c_int as uint8_t,
    0xcc as ::core::ffi::c_int as uint8_t,
    0x34 as ::core::ffi::c_int as uint8_t,
    0xa5 as ::core::ffi::c_int as uint8_t,
    0xe5 as ::core::ffi::c_int as uint8_t,
    0xf1 as ::core::ffi::c_int as uint8_t,
    0x71 as ::core::ffi::c_int as uint8_t,
    0xd8 as ::core::ffi::c_int as uint8_t,
    0x31 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0xc7 as ::core::ffi::c_int as uint8_t,
    0x23 as ::core::ffi::c_int as uint8_t,
    0xc3 as ::core::ffi::c_int as uint8_t,
    0x18 as ::core::ffi::c_int as uint8_t,
    0x96 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x9a as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0xe2 as ::core::ffi::c_int as uint8_t,
    0xeb as ::core::ffi::c_int as uint8_t,
    0x27 as ::core::ffi::c_int as uint8_t,
    0xb2 as ::core::ffi::c_int as uint8_t,
    0x75 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x2c as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0x1b as ::core::ffi::c_int as uint8_t,
    0x6e as ::core::ffi::c_int as uint8_t,
    0x5a as ::core::ffi::c_int as uint8_t,
    0xa0 as ::core::ffi::c_int as uint8_t,
    0x52 as ::core::ffi::c_int as uint8_t,
    0x3b as ::core::ffi::c_int as uint8_t,
    0xd6 as ::core::ffi::c_int as uint8_t,
    0xb3 as ::core::ffi::c_int as uint8_t,
    0x29 as ::core::ffi::c_int as uint8_t,
    0xe3 as ::core::ffi::c_int as uint8_t,
    0x2f as ::core::ffi::c_int as uint8_t,
    0x84 as ::core::ffi::c_int as uint8_t,
    0x53 as ::core::ffi::c_int as uint8_t,
    0xd1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xed as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0xfc as ::core::ffi::c_int as uint8_t,
    0xb1 as ::core::ffi::c_int as uint8_t,
    0x5b as ::core::ffi::c_int as uint8_t,
    0x6a as ::core::ffi::c_int as uint8_t,
    0xcb as ::core::ffi::c_int as uint8_t,
    0xbe as ::core::ffi::c_int as uint8_t,
    0x39 as ::core::ffi::c_int as uint8_t,
    0x4a as ::core::ffi::c_int as uint8_t,
    0x4c as ::core::ffi::c_int as uint8_t,
    0x58 as ::core::ffi::c_int as uint8_t,
    0xcf as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0xef as ::core::ffi::c_int as uint8_t,
    0xaa as ::core::ffi::c_int as uint8_t,
    0xfb as ::core::ffi::c_int as uint8_t,
    0x43 as ::core::ffi::c_int as uint8_t,
    0x4d as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0x85 as ::core::ffi::c_int as uint8_t,
    0x45 as ::core::ffi::c_int as uint8_t,
    0xf9 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x7f as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x3c as ::core::ffi::c_int as uint8_t,
    0x9f as ::core::ffi::c_int as uint8_t,
    0xa8 as ::core::ffi::c_int as uint8_t,
    0x51 as ::core::ffi::c_int as uint8_t,
    0xa3 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x8f as ::core::ffi::c_int as uint8_t,
    0x92 as ::core::ffi::c_int as uint8_t,
    0x9d as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0xf5 as ::core::ffi::c_int as uint8_t,
    0xbc as ::core::ffi::c_int as uint8_t,
    0xb6 as ::core::ffi::c_int as uint8_t,
    0xda as ::core::ffi::c_int as uint8_t,
    0x21 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0xf3 as ::core::ffi::c_int as uint8_t,
    0xd2 as ::core::ffi::c_int as uint8_t,
    0xcd as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x13 as ::core::ffi::c_int as uint8_t,
    0xec as ::core::ffi::c_int as uint8_t,
    0x5f as ::core::ffi::c_int as uint8_t,
    0x97 as ::core::ffi::c_int as uint8_t,
    0x44 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0xc4 as ::core::ffi::c_int as uint8_t,
    0xa7 as ::core::ffi::c_int as uint8_t,
    0x7e as ::core::ffi::c_int as uint8_t,
    0x3d as ::core::ffi::c_int as uint8_t,
    0x64 as ::core::ffi::c_int as uint8_t,
    0x5d as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x73 as ::core::ffi::c_int as uint8_t,
    0x60 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x4f as ::core::ffi::c_int as uint8_t,
    0xdc as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0x2a as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x46 as ::core::ffi::c_int as uint8_t,
    0xee as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0xde as ::core::ffi::c_int as uint8_t,
    0x5e as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0xdb as ::core::ffi::c_int as uint8_t,
    0xe0 as ::core::ffi::c_int as uint8_t,
    0x32 as ::core::ffi::c_int as uint8_t,
    0x3a as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0x5c as ::core::ffi::c_int as uint8_t,
    0xc2 as ::core::ffi::c_int as uint8_t,
    0xd3 as ::core::ffi::c_int as uint8_t,
    0xac as ::core::ffi::c_int as uint8_t,
    0x62 as ::core::ffi::c_int as uint8_t,
    0x91 as ::core::ffi::c_int as uint8_t,
    0x95 as ::core::ffi::c_int as uint8_t,
    0xe4 as ::core::ffi::c_int as uint8_t,
    0x79 as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xc8 as ::core::ffi::c_int as uint8_t,
    0x37 as ::core::ffi::c_int as uint8_t,
    0x6d as ::core::ffi::c_int as uint8_t,
    0x8d as ::core::ffi::c_int as uint8_t,
    0xd5 as ::core::ffi::c_int as uint8_t,
    0x4e as ::core::ffi::c_int as uint8_t,
    0xa9 as ::core::ffi::c_int as uint8_t,
    0x6c as ::core::ffi::c_int as uint8_t,
    0x56 as ::core::ffi::c_int as uint8_t,
    0xf4 as ::core::ffi::c_int as uint8_t,
    0xea as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0x7a as ::core::ffi::c_int as uint8_t,
    0xae as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xba as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0x2e as ::core::ffi::c_int as uint8_t,
    0x1c as ::core::ffi::c_int as uint8_t,
    0xa6 as ::core::ffi::c_int as uint8_t,
    0xb4 as ::core::ffi::c_int as uint8_t,
    0xc6 as ::core::ffi::c_int as uint8_t,
    0xe8 as ::core::ffi::c_int as uint8_t,
    0xdd as ::core::ffi::c_int as uint8_t,
    0x74 as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0x4b as ::core::ffi::c_int as uint8_t,
    0xbd as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x8a as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0x3e as ::core::ffi::c_int as uint8_t,
    0xb5 as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0x48 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xf6 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x61 as ::core::ffi::c_int as uint8_t,
    0x35 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0xb9 as ::core::ffi::c_int as uint8_t,
    0x86 as ::core::ffi::c_int as uint8_t,
    0xc1 as ::core::ffi::c_int as uint8_t,
    0x1d as ::core::ffi::c_int as uint8_t,
    0x9e as ::core::ffi::c_int as uint8_t,
    0xe1 as ::core::ffi::c_int as uint8_t,
    0xf8 as ::core::ffi::c_int as uint8_t,
    0x98 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0x69 as ::core::ffi::c_int as uint8_t,
    0xd9 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0x94 as ::core::ffi::c_int as uint8_t,
    0x9b as ::core::ffi::c_int as uint8_t,
    0x1e as ::core::ffi::c_int as uint8_t,
    0x87 as ::core::ffi::c_int as uint8_t,
    0xe9 as ::core::ffi::c_int as uint8_t,
    0xce as ::core::ffi::c_int as uint8_t,
    0x55 as ::core::ffi::c_int as uint8_t,
    0x28 as ::core::ffi::c_int as uint8_t,
    0xdf as ::core::ffi::c_int as uint8_t,
    0x8c as ::core::ffi::c_int as uint8_t,
    0xa1 as ::core::ffi::c_int as uint8_t,
    0x89 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0xbf as ::core::ffi::c_int as uint8_t,
    0xe6 as ::core::ffi::c_int as uint8_t,
    0x42 as ::core::ffi::c_int as uint8_t,
    0x68 as ::core::ffi::c_int as uint8_t,
    0x41 as ::core::ffi::c_int as uint8_t,
    0x99 as ::core::ffi::c_int as uint8_t,
    0x2d as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0xb0 as ::core::ffi::c_int as uint8_t,
    0x54 as ::core::ffi::c_int as uint8_t,
    0xbb as ::core::ffi::c_int as uint8_t,
    0x16 as ::core::ffi::c_int as uint8_t,
];
unsafe extern "C" fn ble_xt(mut x: uint32_t) -> uint8_t {
    return (x << 1 as ::core::ffi::c_int
        ^ (x >> 7 as ::core::ffi::c_int).wrapping_mul(0x1b as uint32_t)) as uint8_t;
}
unsafe extern "C" fn ble_aes128(
    mut key: *const uint8_t,
    mut in_0: *const uint8_t,
    mut out: *mut uint8_t,
) {
    let mut s: [uint8_t; 16] = [0; 16];
    let mut k: [uint8_t; 16] = [0; 16];
    let mut t: [uint8_t; 16] = [0; 16];
    let mut i: uint32_t = 0;
    let mut r: uint32_t = 0;
    let mut rc: uint32_t = 1 as uint32_t;
    i = 0 as uint32_t;
    while i < 16 as uint32_t {
        k[i as usize] = *key.offset(i as isize);
        s[i as usize] = (*in_0.offset(i as isize) as ::core::ffi::c_int
            ^ *key.offset(i as isize) as ::core::ffi::c_int) as uint8_t;
        i = i.wrapping_add(1);
    }
    r = 1 as uint32_t;
    while r <= 10 as uint32_t {
        i = 0 as uint32_t;
        while i < 16 as uint32_t {
            t[i as usize] = ble_sbox[s[(i
                .wrapping_add((4 as uint32_t).wrapping_mul(i & 3 as uint32_t))
                & 15 as uint32_t) as usize] as usize];
            i = i.wrapping_add(1);
        }
        i = 0 as uint32_t;
        while i < 16 as uint32_t {
            let mut a0: uint8_t = t[i as usize];
            let mut a1: uint8_t = t[i.wrapping_add(1 as uint32_t) as usize];
            let mut a2: uint8_t = t[i.wrapping_add(2 as uint32_t) as usize];
            let mut a3: uint8_t = t[i.wrapping_add(3 as uint32_t) as usize];
            let mut x: uint8_t = (a0 as ::core::ffi::c_int
                ^ a1 as ::core::ffi::c_int
                ^ a2 as ::core::ffi::c_int
                ^ a3 as ::core::ffi::c_int) as uint8_t;
            if r == 10 as uint32_t {
                s[i as usize] = a0;
                s[i.wrapping_add(1 as uint32_t) as usize] = a1;
                s[i.wrapping_add(2 as uint32_t) as usize] = a2;
                s[i.wrapping_add(3 as uint32_t) as usize] = a3;
            } else {
                s[i as usize] = (a0 as ::core::ffi::c_int
                    ^ x as ::core::ffi::c_int
                    ^ ble_xt((a0 as ::core::ffi::c_int ^ a1 as ::core::ffi::c_int) as uint32_t)
                        as ::core::ffi::c_int) as uint8_t;
                s[i.wrapping_add(1 as uint32_t) as usize] = (a1 as ::core::ffi::c_int
                    ^ x as ::core::ffi::c_int
                    ^ ble_xt((a1 as ::core::ffi::c_int ^ a2 as ::core::ffi::c_int) as uint32_t)
                        as ::core::ffi::c_int)
                    as uint8_t;
                s[i.wrapping_add(2 as uint32_t) as usize] = (a2 as ::core::ffi::c_int
                    ^ x as ::core::ffi::c_int
                    ^ ble_xt((a2 as ::core::ffi::c_int ^ a3 as ::core::ffi::c_int) as uint32_t)
                        as ::core::ffi::c_int)
                    as uint8_t;
                s[i.wrapping_add(3 as uint32_t) as usize] = (a3 as ::core::ffi::c_int
                    ^ x as ::core::ffi::c_int
                    ^ ble_xt((a3 as ::core::ffi::c_int ^ a0 as ::core::ffi::c_int) as uint32_t)
                        as ::core::ffi::c_int)
                    as uint8_t;
            }
            i = i.wrapping_add(4 as uint32_t);
        }
        k[0 as ::core::ffi::c_int as usize] = (k[0 as ::core::ffi::c_int as usize]
            as ::core::ffi::c_int
            ^ (ble_sbox[k[13 as ::core::ffi::c_int as usize] as usize] as uint32_t ^ rc) as uint8_t
                as ::core::ffi::c_int) as uint8_t;
        k[1 as ::core::ffi::c_int as usize] = (k[1 as ::core::ffi::c_int as usize]
            as ::core::ffi::c_int
            ^ ble_sbox[k[14 as ::core::ffi::c_int as usize] as usize] as ::core::ffi::c_int)
            as uint8_t;
        k[2 as ::core::ffi::c_int as usize] = (k[2 as ::core::ffi::c_int as usize]
            as ::core::ffi::c_int
            ^ ble_sbox[k[15 as ::core::ffi::c_int as usize] as usize] as ::core::ffi::c_int)
            as uint8_t;
        k[3 as ::core::ffi::c_int as usize] = (k[3 as ::core::ffi::c_int as usize]
            as ::core::ffi::c_int
            ^ ble_sbox[k[12 as ::core::ffi::c_int as usize] as usize] as ::core::ffi::c_int)
            as uint8_t;
        i = 4 as uint32_t;
        while i < 16 as uint32_t {
            k[i as usize] = (k[i as usize] as ::core::ffi::c_int
                ^ k[i.wrapping_sub(4 as uint32_t) as usize] as ::core::ffi::c_int)
                as uint8_t;
            i = i.wrapping_add(1);
        }
        rc = ble_xt(rc) as uint32_t;
        i = 0 as uint32_t;
        while i < 16 as uint32_t {
            s[i as usize] = (s[i as usize] as ::core::ffi::c_int
                ^ k[i as usize] as ::core::ffi::c_int) as uint8_t;
            i = i.wrapping_add(1);
        }
        r = r.wrapping_add(1);
    }
    ble_cpy(
        out as *mut uint8_t,
        &raw mut s as *mut uint8_t,
        16 as uint32_t,
    );
}
unsafe extern "C" fn ble_ccm_block(
    mut c: *const ble_ccm,
    mut flags: uint8_t,
    mut tail: uint32_t,
    mut b: *mut uint8_t,
) {
    *b.offset(0 as ::core::ffi::c_int as isize) = flags;
    *b.offset(1 as ::core::ffi::c_int as isize) = (*c).ctr as uint8_t;
    *b.offset(2 as ::core::ffi::c_int as isize) = ((*c).ctr >> 8 as ::core::ffi::c_int) as uint8_t;
    *b.offset(3 as ::core::ffi::c_int as isize) = ((*c).ctr >> 16 as ::core::ffi::c_int) as uint8_t;
    *b.offset(4 as ::core::ffi::c_int as isize) = ((*c).ctr >> 24 as ::core::ffi::c_int) as uint8_t;
    *b.offset(5 as ::core::ffi::c_int as isize) = ((*c).ctr_hi as uint32_t & 0x7f as uint32_t
        | ((*c).dir as uint32_t) << 7 as ::core::ffi::c_int)
        as uint8_t;
    ble_cpy(
        b.offset(6 as ::core::ffi::c_int as isize),
        &raw const (*c).iv as *const uint8_t,
        8 as uint32_t,
    );
    *b.offset(14 as ::core::ffi::c_int as isize) = (tail >> 8 as ::core::ffi::c_int) as uint8_t;
    *b.offset(15 as ::core::ffi::c_int as isize) = tail as uint8_t;
}
unsafe extern "C" fn ble_ccm_mic(
    mut c: *const ble_ccm,
    mut hdr: uint8_t,
    mut p: *const uint8_t,
    mut len: uint32_t,
    mut mic: *mut uint8_t,
) {
    let mut x: [uint8_t; 16] = [0; 16];
    let mut b: [uint8_t; 16] = [0; 16];
    let mut i: uint32_t = 0;
    let mut j: uint32_t = 0;
    ble_ccm_block(c, 0x49 as uint8_t, len, &raw mut b as *mut uint8_t);
    ble_aes128(
        &raw const (*c).key as *const uint8_t,
        &raw mut b as *mut uint8_t as *const uint8_t,
        &raw mut x as *mut uint8_t,
    );
    x[0 as ::core::ffi::c_int as usize] = (x[0 as ::core::ffi::c_int as usize]
        as ::core::ffi::c_int
        ^ 0 as ::core::ffi::c_int) as uint8_t;
    x[1 as ::core::ffi::c_int as usize] = (x[1 as ::core::ffi::c_int as usize]
        as ::core::ffi::c_int
        ^ 0x1 as ::core::ffi::c_int) as uint8_t;
    x[2 as ::core::ffi::c_int as usize] = (x[2 as ::core::ffi::c_int as usize]
        as ::core::ffi::c_int
        ^ (hdr as ::core::ffi::c_uint & 0xe3 as ::core::ffi::c_uint) as uint8_t
            as ::core::ffi::c_int) as uint8_t;
    ble_aes128(
        &raw const (*c).key as *const uint8_t,
        &raw mut x as *mut uint8_t as *const uint8_t,
        &raw mut x as *mut uint8_t,
    );
    i = 0 as uint32_t;
    while i < len {
        j = 0 as uint32_t;
        while j < 16 as uint32_t && i.wrapping_add(j) < len {
            x[j as usize] = (x[j as usize] as ::core::ffi::c_int
                ^ *p.offset(i.wrapping_add(j) as isize) as ::core::ffi::c_int)
                as uint8_t;
            j = j.wrapping_add(1);
        }
        ble_aes128(
            &raw const (*c).key as *const uint8_t,
            &raw mut x as *mut uint8_t as *const uint8_t,
            &raw mut x as *mut uint8_t,
        );
        i = i.wrapping_add(16 as uint32_t);
    }
    ble_ccm_block(c, 0x1 as uint8_t, 0 as uint32_t, &raw mut b as *mut uint8_t);
    ble_aes128(
        &raw const (*c).key as *const uint8_t,
        &raw mut b as *mut uint8_t as *const uint8_t,
        &raw mut b as *mut uint8_t,
    );
    i = 0 as uint32_t;
    while i < 4 as uint32_t {
        *mic.offset(i as isize) =
            (x[i as usize] as ::core::ffi::c_int ^ b[i as usize] as ::core::ffi::c_int) as uint8_t;
        i = i.wrapping_add(1);
    }
}
unsafe extern "C" fn ble_ccm_ctr(mut c: *const ble_ccm, mut p: *mut uint8_t, mut len: uint32_t) {
    let mut s: [uint8_t; 16] = [0; 16];
    let mut i: uint32_t = 0;
    let mut j: uint32_t = 0;
    i = 0 as uint32_t;
    while i < len {
        ble_ccm_block(
            c,
            0x1 as uint8_t,
            i.wrapping_div(16 as uint32_t).wrapping_add(1 as uint32_t),
            &raw mut s as *mut uint8_t,
        );
        ble_aes128(
            &raw const (*c).key as *const uint8_t,
            &raw mut s as *mut uint8_t as *const uint8_t,
            &raw mut s as *mut uint8_t,
        );
        j = 0 as uint32_t;
        while j < 16 as uint32_t && i.wrapping_add(j) < len {
            let ref mut fresh4 = *p.offset(i.wrapping_add(j) as isize);
            *fresh4 =
                (*fresh4 as ::core::ffi::c_int ^ s[j as usize] as ::core::ffi::c_int) as uint8_t;
            j = j.wrapping_add(1);
        }
        i = i.wrapping_add(16 as uint32_t);
    }
}
unsafe extern "C" fn ble_ccm_step(mut c: *mut ble_ccm) {
    (*c).ctr = (*c).ctr.wrapping_add(1);
    if (*c).ctr == 0 {
        (*c).ctr_hi = (((*c).ctr_hi as ::core::ffi::c_uint).wrapping_add(1 as ::core::ffi::c_uint)
            & 0x7f as ::core::ffi::c_uint) as uint8_t;
    }
}
unsafe extern "C" fn ble_ccm_encrypt(
    mut c: *mut ble_ccm,
    mut hdr: uint8_t,
    mut p: *mut uint8_t,
    mut len: uint8_t,
) {
    ble_ccm_mic(
        c,
        hdr,
        p,
        len as uint32_t,
        p.offset(len as ::core::ffi::c_int as isize),
    );
    ble_ccm_ctr(c, p, len as uint32_t);
    ble_ccm_step(c);
}
unsafe extern "C" fn ble_ccm_decrypt(
    mut c: *mut ble_ccm,
    mut hdr: uint8_t,
    mut p: *mut uint8_t,
    mut len: uint8_t,
) -> ::core::ffi::c_int {
    let mut mic: [uint8_t; 4] = [0; 4];
    if (len as ::core::ffi::c_uint) < 5 as ::core::ffi::c_uint {
        return 0 as ::core::ffi::c_int;
    }
    len = (len as ::core::ffi::c_uint).wrapping_sub(4 as ::core::ffi::c_uint) as uint8_t;
    ble_ccm_ctr(c, p, len as uint32_t);
    ble_ccm_mic(c, hdr, p, len as uint32_t, &raw mut mic as *mut uint8_t);
    if ble_eq(
        &raw mut mic as *mut uint8_t,
        p.offset(len as ::core::ffi::c_int as isize),
        4 as uint32_t,
    ) == 0
    {
        ble_ccm_ctr(c, p, len as uint32_t);
        return 0 as ::core::ffi::c_int;
    }
    ble_ccm_step(c);
    return 1 as ::core::ffi::c_int;
}
unsafe extern "C" fn ble_e_le(
    mut k: *const uint8_t,
    mut in_0: *const uint8_t,
    mut out: *mut uint8_t,
) {
    let mut kb: [uint8_t; 16] = [0; 16];
    let mut ib: [uint8_t; 16] = [0; 16];
    let mut ob: [uint8_t; 16] = [0; 16];
    let mut i: uint32_t = 0;
    i = 0 as uint32_t;
    while i < 16 as uint32_t {
        kb[i as usize] = *k.offset((15 as uint32_t).wrapping_sub(i) as isize);
        ib[i as usize] = *in_0.offset((15 as uint32_t).wrapping_sub(i) as isize);
        i = i.wrapping_add(1);
    }
    ble_aes128(
        &raw mut kb as *mut uint8_t as *const uint8_t,
        &raw mut ib as *mut uint8_t as *const uint8_t,
        &raw mut ob as *mut uint8_t,
    );
    i = 0 as uint32_t;
    while i < 16 as uint32_t {
        *out.offset(i as isize) = ob[(15 as uint32_t).wrapping_sub(i) as usize];
        i = i.wrapping_add(1);
    }
}
unsafe extern "C" fn ble_smp_c1(
    mut k: *const uint8_t,
    mut r: *const uint8_t,
    mut preq: *const uint8_t,
    mut pres: *const uint8_t,
    mut iat: uint8_t,
    mut ia: *const uint8_t,
    mut rat: uint8_t,
    mut ra: *const uint8_t,
    mut out: *mut uint8_t,
) {
    let mut p: [uint8_t; 16] = [0; 16];
    let mut x: [uint8_t; 16] = [0; 16];
    let mut i: uint32_t = 0;
    p[0 as ::core::ffi::c_int as usize] = iat;
    p[1 as ::core::ffi::c_int as usize] = rat;
    ble_cpy(
        (&raw mut p as *mut uint8_t).offset(2 as ::core::ffi::c_int as isize),
        preq as *const uint8_t,
        7 as uint32_t,
    );
    ble_cpy(
        (&raw mut p as *mut uint8_t).offset(9 as ::core::ffi::c_int as isize),
        pres as *const uint8_t,
        7 as uint32_t,
    );
    i = 0 as uint32_t;
    while i < 16 as uint32_t {
        x[i as usize] = (*r.offset(i as isize) as ::core::ffi::c_int
            ^ p[i as usize] as ::core::ffi::c_int) as uint8_t;
        i = i.wrapping_add(1);
    }
    ble_e_le(
        k,
        &raw mut x as *mut uint8_t as *const uint8_t,
        &raw mut x as *mut uint8_t,
    );
    ble_cpy(
        &raw mut p as *mut uint8_t,
        ra as *const uint8_t,
        6 as uint32_t,
    );
    ble_cpy(
        (&raw mut p as *mut uint8_t).offset(6 as ::core::ffi::c_int as isize),
        ia as *const uint8_t,
        6 as uint32_t,
    );
    ble_zero(
        (&raw mut p as *mut uint8_t).offset(12 as ::core::ffi::c_int as isize),
        4 as uint32_t,
    );
    i = 0 as uint32_t;
    while i < 16 as uint32_t {
        x[i as usize] =
            (x[i as usize] as ::core::ffi::c_int ^ p[i as usize] as ::core::ffi::c_int) as uint8_t;
        i = i.wrapping_add(1);
    }
    ble_e_le(k, &raw mut x as *mut uint8_t as *const uint8_t, out);
}
unsafe extern "C" fn ble_smp_s1(
    mut k: *const uint8_t,
    mut r1: *const uint8_t,
    mut r2: *const uint8_t,
    mut out: *mut uint8_t,
) {
    let mut x: [uint8_t; 16] = [0; 16];
    ble_cpy(
        &raw mut x as *mut uint8_t,
        r2 as *const uint8_t,
        8 as uint32_t,
    );
    ble_cpy(
        (&raw mut x as *mut uint8_t).offset(8 as ::core::ffi::c_int as isize),
        r1 as *const uint8_t,
        8 as uint32_t,
    );
    ble_e_le(k, &raw mut x as *mut uint8_t as *const uint8_t, out);
}
unsafe extern "C" fn ble_smp_passkey_tk(mut passkey: uint32_t, mut tk: *mut uint8_t) {
    ble_zero(tk as *mut uint8_t, 16 as uint32_t);
    *tk.offset(0 as ::core::ffi::c_int as isize) = passkey as uint8_t;
    *tk.offset(1 as ::core::ffi::c_int as isize) = (passkey >> 8 as ::core::ffi::c_int) as uint8_t;
    *tk.offset(2 as ::core::ffi::c_int as isize) = (passkey >> 16 as ::core::ffi::c_int) as uint8_t;
}
static mut BM_CIN_LEN: [uint8_t; 16] = [
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    1 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    1 as ::core::ffi::c_int as uint8_t,
];
unsafe extern "C" fn bm_data_len(mut st: uint8_t) -> uint8_t {
    if (st as ::core::ffi::c_uint) < 0xf0 as ::core::ffi::c_uint {
        return (if st as ::core::ffi::c_uint & 0xe0 as ::core::ffi::c_uint
            == 0xc0 as ::core::ffi::c_uint
        {
            1 as ::core::ffi::c_uint
        } else {
            2 as ::core::ffi::c_uint
        }) as uint8_t;
    }
    return (if st as ::core::ffi::c_uint == 0xf2 as ::core::ffi::c_uint {
        2 as ::core::ffi::c_uint
    } else if st as ::core::ffi::c_uint == 0xf1 as ::core::ffi::c_uint
        || st as ::core::ffi::c_uint == 0xf3 as ::core::ffi::c_uint
    {
        1 as ::core::ffi::c_uint
    } else {
        0 as ::core::ffi::c_uint
    }) as uint8_t;
}
unsafe extern "C" fn ble_midi_enc_reset(mut e: *mut ble_midi_enc) {
    (*e).sysex = 0 as uint8_t;
}
unsafe extern "C" fn ble_midi_enc_begin(
    mut e: *mut ble_midi_enc,
    mut buf: *mut uint8_t,
    mut cap: uint16_t,
) {
    (*e).buf = buf;
    (*e).cap = cap;
    (*e).len = 0 as uint16_t;
    (*e).lo = 0xff as uint8_t;
    (*e).rs = 0 as uint8_t;
}
unsafe extern "C" fn ble_midi_enc_len(mut e: *const ble_midi_enc) -> uint16_t {
    return (if (*e).len as ::core::ffi::c_uint > 1 as ::core::ffi::c_uint {
        (*e).len as ::core::ffi::c_int
    } else {
        0 as ::core::ffi::c_int
    }) as uint16_t;
}
unsafe extern "C" fn bm_kind(
    mut cin: uint32_t,
    mut b: *const uint8_t,
    mut n: uint32_t,
    mut open: uint8_t,
) -> ::core::ffi::c_char {
    let mut i: uint32_t = 0;
    let mut last: uint32_t = n.wrapping_sub(1 as uint32_t);
    if cin >= 8 as uint32_t {
        return (if cin == 0xf as uint32_t {
            if *b.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
                >= 0xf8 as ::core::ffi::c_uint
            {
                'r' as i32
            } else if *b.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
                == 0xf6 as ::core::ffi::c_uint
            {
                's' as i32
            } else {
                0 as ::core::ffi::c_int
            }
        } else if (*b.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
            >> 4 as ::core::ffi::c_int) as uint32_t
            == cin
            && (*b.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
                | (if n > 2 as uint32_t {
                    *b.offset(2 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
                } else {
                    0 as ::core::ffi::c_uint
                }))
                & 0x80 as ::core::ffi::c_uint
                == 0
        {
            'c' as i32
        } else {
            0 as ::core::ffi::c_int
        }) as ::core::ffi::c_char;
    }
    if cin == 2 as uint32_t
        || cin == 3 as uint32_t
        || cin == 5 as uint32_t
            && *b.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
                != 0xf7 as ::core::ffi::c_uint
    {
        return (if (bm_data_len(*b.offset(0 as ::core::ffi::c_int as isize)) as uint32_t)
            .wrapping_add(1 as uint32_t)
            == n
            && *b.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
                >= 0xf1 as ::core::ffi::c_uint
            && *b.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
                <= 0xf6 as ::core::ffi::c_uint
            && *b.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
                != 0xf4 as ::core::ffi::c_uint
            && *b.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
                != 0xf5 as ::core::ffi::c_uint
            && !(n > 1 as uint32_t
                && *b.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
                    & 0x80 as ::core::ffi::c_uint
                    != 0)
            && !(n > 2 as uint32_t
                && *b.offset(2 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
                    & 0x80 as ::core::ffi::c_uint
                    != 0)
        {
            's' as i32
        } else {
            0 as ::core::ffi::c_int
        }) as ::core::ffi::c_char;
    }
    i = 0 as uint32_t;
    while i < n {
        if if *b.offset(i as isize) as ::core::ffi::c_uint == 0xf0 as ::core::ffi::c_uint {
            (i != 0 as uint32_t) as ::core::ffi::c_int
        } else if *b.offset(i as isize) as ::core::ffi::c_uint == 0xf7 as ::core::ffi::c_uint {
            (cin == 4 as uint32_t || i != last) as ::core::ffi::c_int
        } else {
            (*b.offset(i as isize) as ::core::ffi::c_uint & 0x80 as ::core::ffi::c_uint
                != 0 as ::core::ffi::c_uint) as ::core::ffi::c_int
        } != 0
        {
            return 0 as ::core::ffi::c_char;
        }
        i = i.wrapping_add(1);
    }
    return (if *b.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
        == 0xf0 as ::core::ffi::c_uint
        || open as ::core::ffi::c_int != 0
    {
        'x' as i32
    } else {
        0 as ::core::ffi::c_int
    }) as ::core::ffi::c_char;
}
unsafe extern "C" fn ble_midi_enc_add(
    mut e: *mut ble_midi_enc,
    mut pkt: uint32_t,
    mut t_ms: uint32_t,
) -> ::core::ffi::c_int {
    let mut b: [uint8_t; 3] = [0; 3];
    let mut o: [uint8_t; 8] = [0; 8];
    let mut hi: uint8_t = (t_ms >> 7 as ::core::ffi::c_int & 0x3f as uint32_t) as uint8_t;
    let mut lo: uint8_t = (t_ms & 0x7f as uint32_t) as uint8_t;
    let mut cin: uint32_t = pkt & 15 as uint32_t;
    let mut n: uint32_t = BM_CIN_LEN[cin as usize] as uint32_t;
    let mut i: uint32_t = 0;
    let mut k: uint32_t = 0 as uint32_t;
    let mut ts: uint32_t = 0 as uint32_t;
    let mut fresh: uint32_t = ((*e).len as ::core::ffi::c_int == 0 as ::core::ffi::c_int)
        as ::core::ffi::c_int as uint32_t;
    let mut kind: ::core::ffi::c_char = 0;
    b[0 as ::core::ffi::c_int as usize] = (pkt >> 8 as ::core::ffi::c_int) as uint8_t;
    b[1 as ::core::ffi::c_int as usize] = (pkt >> 16 as ::core::ffi::c_int) as uint8_t;
    b[2 as ::core::ffi::c_int as usize] = (pkt >> 24 as ::core::ffi::c_int) as uint8_t;
    if n == 0 || {
        kind = bm_kind(cin, &raw mut b as *mut uint8_t, n, (*e).sysex);
        kind == 0
    } {
        return -(1 as ::core::ffi::c_int);
    }
    if kind as ::core::ffi::c_int == 'c' as i32
        && 1 as ::core::ffi::c_int != 0
        && (*e).rs as ::core::ffi::c_int
            == b[0 as ::core::ffi::c_int as usize] as ::core::ffi::c_int
        && fresh == 0
    {
        let fresh10 = k;
        k = k.wrapping_add(1);
        o[fresh10 as usize] = (0x80 as ::core::ffi::c_uint | lo as ::core::ffi::c_uint) as uint8_t;
        ts = 1 as uint32_t;
        i = 1 as uint32_t;
        while i < n {
            let fresh11 = k;
            k = k.wrapping_add(1);
            o[fresh11 as usize] = b[i as usize];
            i = i.wrapping_add(1);
        }
    } else {
        i = 0 as uint32_t;
        while i < n {
            if b[i as usize] as ::core::ffi::c_uint & 0x80 as ::core::ffi::c_uint != 0 {
                let fresh12 = k;
                k = k.wrapping_add(1);
                o[fresh12 as usize] =
                    (0x80 as ::core::ffi::c_uint | lo as ::core::ffi::c_uint) as uint8_t;
                ts = 1 as uint32_t;
            }
            let fresh13 = k;
            k = k.wrapping_add(1);
            o[fresh13 as usize] = b[i as usize];
            i = i.wrapping_add(1);
        }
    }
    if ts != 0 && fresh == 0 {
        let mut up: uint8_t = (((*e).hi as ::core::ffi::c_uint)
            .wrapping_add(1 as ::core::ffi::c_uint)
            & 0x3f as ::core::ffi::c_uint) as uint8_t;
        if if (*e).lo as ::core::ffi::c_uint == 0xff as ::core::ffi::c_uint {
            (hi as ::core::ffi::c_int != (*e).hi as ::core::ffi::c_int) as ::core::ffi::c_int
        } else {
            !(hi as ::core::ffi::c_int == (*e).hi as ::core::ffi::c_int
                && lo as ::core::ffi::c_int >= (*e).lo as ::core::ffi::c_int
                || hi as ::core::ffi::c_int == up as ::core::ffi::c_int
                    && (lo as ::core::ffi::c_int) < (*e).lo as ::core::ffi::c_int)
                as ::core::ffi::c_int
        } != 0
        {
            return 0 as ::core::ffi::c_int;
        }
    }
    if ((*e).len as uint32_t).wrapping_add(fresh).wrapping_add(k) > (*e).cap as uint32_t {
        return 0 as ::core::ffi::c_int;
    }
    if fresh != 0 {
        let fresh14 = (*e).len;
        (*e).len = (*e).len.wrapping_add(1);
        *(*e).buf.offset(fresh14 as isize) =
            (0x80 as ::core::ffi::c_uint | hi as ::core::ffi::c_uint) as uint8_t;
        (*e).hi = hi;
    }
    i = 0 as uint32_t;
    while i < k {
        let fresh15 = (*e).len;
        (*e).len = (*e).len.wrapping_add(1);
        *(*e).buf.offset(fresh15 as isize) = o[i as usize];
        i = i.wrapping_add(1);
    }
    if ts != 0 {
        (*e).hi = hi;
        (*e).lo = lo;
    }
    if kind as ::core::ffi::c_int == 'x' as i32 {
        (*e).sysex = (b[n.wrapping_sub(1 as uint32_t) as usize] as ::core::ffi::c_uint
            != 0xf7 as ::core::ffi::c_uint) as ::core::ffi::c_int as uint8_t;
        (*e).rs = 0 as uint8_t;
    } else if kind as ::core::ffi::c_int != 'r' as i32 {
        (*e).sysex = 0 as uint8_t;
        (*e).rs = (if kind as ::core::ffi::c_int == 'c' as i32 {
            b[0 as ::core::ffi::c_int as usize] as ::core::ffi::c_uint
        } else {
            0 as ::core::ffi::c_uint
        }) as uint8_t;
    }
    return 1 as ::core::ffi::c_int;
}
unsafe extern "C" fn ble_midi_dec_reset(mut d: *mut ble_midi_dec) {
    (*d).sx_n = 0 as uint8_t;
    (*d).sysex = (*d).sx_n;
    (*d).cur = (*d).sysex;
    (*d).got = (*d).cur;
    (*d).need = (*d).got;
    (*d).rs = (*d).need;
}
unsafe extern "C" fn bm_sx_put(
    mut d: *mut ble_midi_dec,
    mut b: uint8_t,
    mut ts: uint16_t,
    mut sink: ble_midi_sink,
    mut ctx: *mut ::core::ffi::c_void,
) {
    let fresh16 = (*d).sx_n;
    (*d).sx_n = (*d).sx_n.wrapping_add(1);
    (*d).sx[fresh16 as usize] = b;
    if b as ::core::ffi::c_uint == 0xf7 as ::core::ffi::c_uint {
        let mut pkt: uint32_t = (4 as uint32_t).wrapping_add((*d).sx_n as uint32_t);
        let mut i: uint32_t = 0;
        i = 0 as uint32_t;
        while i < (*d).sx_n as uint32_t {
            pkt |= ((*d).sx[i as usize] as uint32_t)
                << (8 as uint32_t).wrapping_add((8 as uint32_t).wrapping_mul(i));
            i = i.wrapping_add(1);
        }
        sink.expect("non-null function pointer")(ctx, pkt, ts);
        (*d).sx_n = 0 as uint8_t;
        (*d).sysex = 0 as uint8_t;
    } else if (*d).sx_n as ::core::ffi::c_uint == 3 as ::core::ffi::c_uint {
        sink.expect("non-null function pointer")(
            ctx,
            4 as uint32_t
                | ((*d).sx[0 as ::core::ffi::c_int as usize] as uint32_t)
                    << 8 as ::core::ffi::c_int
                | ((*d).sx[1 as ::core::ffi::c_int as usize] as uint32_t)
                    << 16 as ::core::ffi::c_int
                | ((*d).sx[2 as ::core::ffi::c_int as usize] as uint32_t)
                    << 24 as ::core::ffi::c_int,
            ts,
        );
        (*d).sx_n = 0 as uint8_t;
    }
}
unsafe extern "C" fn bm_emit(
    mut d: *mut ble_midi_dec,
    mut ts: uint16_t,
    mut sink: ble_midi_sink,
    mut ctx: *mut ::core::ffi::c_void,
) {
    let mut st: uint32_t = (*d).cur as uint32_t;
    let mut cin: uint32_t = if st < 0xf0 as uint32_t {
        st >> 4 as ::core::ffi::c_int
    } else if (*d).need as ::core::ffi::c_uint == 2 as ::core::ffi::c_uint {
        3 as uint32_t
    } else if (*d).need as ::core::ffi::c_uint == 1 as ::core::ffi::c_uint {
        2 as uint32_t
    } else {
        5 as uint32_t
    };
    sink.expect("non-null function pointer")(
        ctx,
        cin | st << 8 as ::core::ffi::c_int
            | ((*d).d[0 as ::core::ffi::c_int as usize] as uint32_t) << 16 as ::core::ffi::c_int
            | ((*d).d[1 as ::core::ffi::c_int as usize] as uint32_t) << 24 as ::core::ffi::c_int,
        ts,
    );
    (*d).got = 0 as uint8_t;
    (*d).d[1 as ::core::ffi::c_int as usize] = 0 as uint8_t;
    (*d).d[0 as ::core::ffi::c_int as usize] = (*d).d[1 as ::core::ffi::c_int as usize];
    if st >= 0xf0 as uint32_t {
        (*d).cur = 0 as uint8_t;
    }
}
unsafe extern "C" fn bm_status(
    mut d: *mut ble_midi_dec,
    mut b: uint8_t,
    mut ts: uint16_t,
    mut sink: ble_midi_sink,
    mut ctx: *mut ::core::ffi::c_void,
) {
    if b as ::core::ffi::c_uint >= 0xf8 as ::core::ffi::c_uint {
        sink.expect("non-null function pointer")(
            ctx,
            0xf as uint32_t | (b as uint32_t) << 8 as ::core::ffi::c_int,
            ts,
        );
        return;
    }
    if (*d).sysex != 0 {
        if b as ::core::ffi::c_uint == 0xf7 as ::core::ffi::c_uint {
            bm_sx_put(d, b, ts, sink, ctx);
            return;
        }
        (*d).sysex = 0 as uint8_t;
        (*d).sx_n = 0 as uint8_t;
    }
    (*d).got = 0 as uint8_t;
    (*d).d[1 as ::core::ffi::c_int as usize] = 0 as uint8_t;
    (*d).d[0 as ::core::ffi::c_int as usize] = (*d).d[1 as ::core::ffi::c_int as usize];
    if b as ::core::ffi::c_uint == 0xf0 as ::core::ffi::c_uint {
        (*d).cur = 0 as uint8_t;
        (*d).rs = (*d).cur;
        (*d).sysex = 1 as uint8_t;
        bm_sx_put(d, b, ts, sink, ctx);
        return;
    }
    if b as ::core::ffi::c_uint == 0xf7 as ::core::ffi::c_uint
        || b as ::core::ffi::c_uint == 0xf4 as ::core::ffi::c_uint
        || b as ::core::ffi::c_uint == 0xf5 as ::core::ffi::c_uint
    {
        (*d).cur = 0 as uint8_t;
        (*d).rs = (*d).cur;
        return;
    }
    (*d).cur = b;
    (*d).need = bm_data_len(b);
    (*d).rs = (if (b as ::core::ffi::c_uint) < 0xf0 as ::core::ffi::c_uint {
        b as ::core::ffi::c_uint
    } else {
        0 as ::core::ffi::c_uint
    }) as uint8_t;
    if (*d).need == 0 {
        bm_emit(d, ts, sink, ctx);
    }
}
unsafe extern "C" fn bm_data(
    mut d: *mut ble_midi_dec,
    mut b: uint8_t,
    mut ts: uint16_t,
    mut sink: ble_midi_sink,
    mut ctx: *mut ::core::ffi::c_void,
) {
    if (*d).sysex != 0 {
        bm_sx_put(d, b, ts, sink, ctx);
        return;
    }
    if (*d).cur == 0 {
        if (*d).rs == 0 {
            return;
        }
        (*d).cur = (*d).rs;
        (*d).need = bm_data_len((*d).rs);
        (*d).got = 0 as uint8_t;
    }
    let fresh17 = (*d).got;
    (*d).got = (*d).got.wrapping_add(1);
    (*d).d[fresh17 as usize] = b;
    if (*d).got as ::core::ffi::c_int == (*d).need as ::core::ffi::c_int {
        bm_emit(d, ts, sink, ctx);
    }
}
unsafe extern "C" fn ble_midi_dec(
    mut d: *mut ble_midi_dec,
    mut p: *const uint8_t,
    mut n: uint16_t,
    mut sink: ble_midi_sink,
    mut ctx: *mut ::core::ffi::c_void,
) -> ::core::ffi::c_int {
    let mut i: uint32_t = 0;
    let mut hi: uint32_t = 0;
    let mut lo: uint32_t = 0xff as uint32_t;
    let mut ts: uint32_t = 0;
    let mut after_ts: uint32_t = 0 as uint32_t;
    if (n as ::core::ffi::c_uint) < 1 as ::core::ffi::c_uint
        || *p.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
            & 0xc0 as ::core::ffi::c_uint
            != 0x80 as ::core::ffi::c_uint
    {
        return 0 as ::core::ffi::c_int;
    }
    hi = (*p.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
        & 0x3f as ::core::ffi::c_uint) as uint32_t;
    ts = hi << 7 as ::core::ffi::c_int;
    i = 1 as uint32_t;
    while i < n as uint32_t {
        let mut b: uint8_t = *p.offset(i as isize);
        if b as ::core::ffi::c_uint & 0x80 as ::core::ffi::c_uint == 0 {
            bm_data(d, b, ts as uint16_t, sink, ctx);
            after_ts = 0 as uint32_t;
        } else if after_ts == 0 {
            if lo != 0xff as uint32_t && (b as uint32_t & 0x7f as uint32_t) < lo {
                hi = hi.wrapping_add(1 as uint32_t) & 0x3f as uint32_t;
            }
            lo = (b as ::core::ffi::c_uint & 0x7f as ::core::ffi::c_uint) as uint32_t;
            ts = hi << 7 as ::core::ffi::c_int | lo;
            after_ts = 1 as uint32_t;
        } else {
            bm_status(d, b, ts as uint16_t, sink, ctx);
            after_ts = 0 as uint32_t;
        }
        i = i.wrapping_add(1);
    }
    if (*d).sysex == 0 {
        (*d).cur = 0 as uint8_t;
        (*d).got = 0 as uint8_t;
    }
    return 1 as ::core::ffi::c_int;
}
unsafe extern "C" fn ble_midi_last_ts(mut p: *const uint8_t, mut n: uint16_t) -> uint16_t {
    let mut i: uint32_t = 0;
    let mut hi: uint32_t = 0;
    let mut lo: uint32_t = 0xff as uint32_t;
    let mut after_ts: uint32_t = 0 as uint32_t;
    if n == 0 {
        return 0 as uint16_t;
    }
    hi = (*p.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
        & 0x3f as ::core::ffi::c_uint) as uint32_t;
    i = 1 as uint32_t;
    while i < n as uint32_t {
        if *p.offset(i as isize) as ::core::ffi::c_uint & 0x80 as ::core::ffi::c_uint == 0 {
            after_ts = 0 as uint32_t;
        } else if after_ts == 0 {
            if lo != 0xff as uint32_t && (*p.offset(i as isize) as uint32_t & 0x7f as uint32_t) < lo
            {
                hi = hi.wrapping_add(1 as uint32_t) & 0x3f as uint32_t;
            }
            lo = (*p.offset(i as isize) as ::core::ffi::c_uint & 0x7f as ::core::ffi::c_uint)
                as uint32_t;
            after_ts = 1 as uint32_t;
        } else {
            after_ts = 0 as uint32_t;
        }
        i = i.wrapping_add(1);
    }
    return (hi << 7 as ::core::ffi::c_int
        | (if lo == 0xff as uint32_t {
            0 as uint32_t
        } else {
            lo
        })) as uint16_t;
}
static mut bll: C2RustUnnamed_7 = C2RustUnnamed_7 {
    state: 0,
    enabled: 0,
    addr_rand: 0,
    scan_want: 0,
    addr: [0; 6],
    adv: [0; 39],
    adv_len: 0,
    sr: [0; 39],
    sr_len: 0,
    interval: 0,
    timeout: 0,
    last_evt: 0,
    win_size: 0,
    established: 0,
    chm: [0; 5],
    win_offset: 0,
    t_start: 0,
    t_rx: 0,
    max_tx: 0,
    max_rx: 0,
    peer_len: [0; 4],
    peer_feat: 0,
    feat_known: 0,
    ver_sent: 0,
    len_done: 0,
    peer: [0; 6],
    peer_rand: 0,
    central: 0,
    upd_pending: 0,
    chm_pending: 0,
    upd: ble_hw_conn_upd {
        win_size: 0,
        win_offset: 0,
        interval: 0,
        latency: 0,
        timeout: 0,
        instant: 0,
    },
    new_chm: [0; 5],
    chm_instant: 0,
    lproc: 0,
    rproc: 0,
    lproc_t: 0,
    rproc_t: 0,
    term_rx: 0,
    term_reason: 0,
    handed: 0,
    acked: 0,
    term_seq: 0,
    term_out: 0,
    ctrl: [[0; 24]; 4],
    ctrl_len: [0; 4],
    ctrl_rd: 0,
    ctrl_n: 0,
    ring: [0; 1024],
    wr: 0,
    rd: 0,
    off: 0,
    enc_rx: 0,
    enc_tx: 0,
    tx_paused: 0,
    ccm_rx: ble_ccm {
        key: [0; 16],
        iv: [0; 8],
        ctr: 0,
        ctr_hi: 0,
        dir: 0,
    },
    ccm_tx: ble_ccm {
        key: [0; 16],
        iv: [0; 8],
        ctr: 0,
        ctr_hi: 0,
        dir: 0,
    },
    rxbuf: [0; 255],
};
unsafe extern "C" fn ble_ll_init(mut addr: *const uint8_t, mut addr_random: uint8_t) {
    ble_zero(
        &raw mut bll as *mut uint8_t,
        ::core::mem::size_of::<C2RustUnnamed_7>() as uint32_t,
    );
    ble_cpy(
        &raw mut bll.addr as *mut uint8_t,
        addr as *const uint8_t,
        6 as uint32_t,
    );
    bll.addr_rand = (if addr_random as ::core::ffi::c_int != 0 {
        1 as ::core::ffi::c_uint
    } else {
        0 as ::core::ffi::c_uint
    }) as uint8_t;
    ble_ll_set_adv_data(
        ::core::ptr::null::<uint8_t>(),
        0 as uint8_t,
        ::core::ptr::null::<uint8_t>(),
        0 as uint8_t,
    );
}
unsafe extern "C" fn ll_adv_pdu(
    mut pdu: *mut uint8_t,
    mut type_0: uint8_t,
    mut d: *const uint8_t,
    mut n: uint8_t,
) -> uint8_t {
    if n as ::core::ffi::c_uint > 31 as ::core::ffi::c_uint {
        n = 31 as uint8_t;
    }
    *pdu.offset(0 as ::core::ffi::c_int as isize) = (type_0 as ::core::ffi::c_int
        | (bll.addr_rand as ::core::ffi::c_int) << 6 as ::core::ffi::c_int)
        as uint8_t;
    *pdu.offset(1 as ::core::ffi::c_int as isize) =
        (6 as ::core::ffi::c_uint).wrapping_add(n as ::core::ffi::c_uint) as uint8_t;
    ble_cpy(
        pdu.offset(2 as ::core::ffi::c_int as isize),
        &raw mut bll.addr as *mut uint8_t,
        6 as uint32_t,
    );
    ble_cpy(
        pdu.offset(8 as ::core::ffi::c_int as isize),
        d,
        n as uint32_t,
    );
    return (8 as ::core::ffi::c_uint).wrapping_add(n as ::core::ffi::c_uint) as uint8_t;
}
unsafe extern "C" fn ll_adv_start() {
    let mut a: ble_hw_adv = ble_hw_adv {
        adv: ::core::ptr::null::<uint8_t>(),
        adv_len: 0,
        scan_rsp: ::core::ptr::null::<uint8_t>(),
        scan_rsp_len: 0,
        interval: 0,
        channels: 0,
    };
    a.adv = &raw mut bll.adv as *mut uint8_t;
    a.adv_len = bll.adv_len;
    a.scan_rsp = &raw mut bll.sr as *mut uint8_t;
    a.scan_rsp_len = bll.sr_len;
    a.interval = 160 as uint16_t;
    a.channels = 7 as uint8_t;
    bll.state = LL_ADV as ::core::ffi::c_int as uint8_t;
    ble_hw_adv_start(&raw mut a);
}
unsafe extern "C" fn ble_ll_set_adv_data(
    mut ad: *const uint8_t,
    mut ad_len: uint8_t,
    mut sr: *const uint8_t,
    mut sr_len: uint8_t,
) {
    bll.adv_len = ll_adv_pdu(&raw mut bll.adv as *mut uint8_t, 0 as uint8_t, ad, ad_len);
    bll.sr_len = ll_adv_pdu(&raw mut bll.sr as *mut uint8_t, 0x4 as uint8_t, sr, sr_len);
    if bll.state as ::core::ffi::c_int == LL_ADV as ::core::ffi::c_int {
        ll_adv_start();
    }
}
unsafe extern "C" fn ble_ll_connected() -> ::core::ffi::c_int {
    return (bll.state as ::core::ffi::c_int == LL_CONN as ::core::ffi::c_int)
        as ::core::ffi::c_int;
}
unsafe extern "C" fn ble_ll_interval() -> uint16_t {
    return (if bll.state as ::core::ffi::c_int == LL_CONN as ::core::ffi::c_int {
        bll.interval as ::core::ffi::c_int
    } else {
        0 as ::core::ffi::c_int
    }) as uint16_t;
}
unsafe extern "C" fn ble_ll_addrs(mut own: *mut uint8_t, mut peer: *mut uint8_t) -> uint8_t {
    ble_cpy(
        own as *mut uint8_t,
        &raw mut bll.addr as *mut uint8_t,
        6 as uint32_t,
    );
    ble_cpy(
        peer as *mut uint8_t,
        &raw mut bll.peer as *mut uint8_t,
        6 as uint32_t,
    );
    return (bll.addr_rand as ::core::ffi::c_int
        | (bll.peer_rand as ::core::ffi::c_int) << 1 as ::core::ffi::c_int) as uint8_t;
}
unsafe extern "C" fn ble_ll_encrypted() -> ::core::ffi::c_int {
    return (bll.state as ::core::ffi::c_int == LL_CONN as ::core::ffi::c_int
        && bll.enc_tx as ::core::ffi::c_int != 0) as ::core::ffi::c_int;
}
unsafe extern "C" fn ll_close_by(mut reason: uint8_t, mut by: uint8_t) {
    ble_hw_time_us();
    if !(by as ::core::ffi::c_int == BDC_SUPERVISION as ::core::ffi::c_int) {
        if !(by as ::core::ffi::c_int == BDC_ESTABLISH as ::core::ffi::c_int) {
            by as ::core::ffi::c_int == BDC_PEER as ::core::ffi::c_int;
        }
    }
    ble_hw_conn_stop();
    bll.state = LL_OFF as ::core::ffi::c_int as uint8_t;
    ble_host_disconnected(reason);
    ll_idle();
}
unsafe extern "C" fn ll_close(mut reason: uint8_t) {
    ll_close_by(reason, BDC_PROTOCOL as ::core::ffi::c_int as uint8_t);
}
unsafe extern "C" fn ll_idle() {
    if bll.enabled as ::core::ffi::c_int != 0 && bll.scan_want as ::core::ffi::c_int != 0 {
        ll_scan_start();
        return;
    }
    if bll.enabled != 0 {
        ll_adv_start();
    }
}
unsafe extern "C" fn ble_ll_enable(mut on: ::core::ffi::c_int) {
    bll.enabled = (if on != 0 {
        1 as ::core::ffi::c_uint
    } else {
        0 as ::core::ffi::c_uint
    }) as uint8_t;
    if on != 0 && bll.state as ::core::ffi::c_int == LL_OFF as ::core::ffi::c_int {
        ll_idle();
    } else if on == 0 && bll.state as ::core::ffi::c_int == LL_ADV as ::core::ffi::c_int {
        ble_hw_adv_stop();
        bll.state = LL_OFF as ::core::ffi::c_int as uint8_t;
    } else if on == 0 && bll.state as ::core::ffi::c_int == LL_SCAN as ::core::ffi::c_int {
        ble_hw_scan_stop();
        bll.state = LL_OFF as ::core::ffi::c_int as uint8_t;
    } else if on == 0 && bll.state as ::core::ffi::c_int == LL_INIT as ::core::ffi::c_int {
        ble_hw_init_stop();
        bll.state = LL_OFF as ::core::ffi::c_int as uint8_t;
    } else if on == 0 && bll.state as ::core::ffi::c_int == LL_CONN as ::core::ffi::c_int {
        ble_ll_disconnect(BLE_ERR_REMOTE_USER as ::core::ffi::c_int as uint8_t);
    }
}
unsafe extern "C" fn ll_params_ok(
    mut interval: uint32_t,
    mut latency: uint32_t,
    mut timeout: uint32_t,
) -> ::core::ffi::c_int {
    return (interval >= 6 as uint32_t
        && interval <= 3200 as uint32_t
        && timeout >= 10 as uint32_t
        && timeout <= 3200 as uint32_t
        && latency <= 499 as uint32_t
        && timeout.wrapping_mul(4 as uint32_t)
            > (1 as uint32_t).wrapping_add(latency).wrapping_mul(interval))
        as ::core::ffi::c_int;
}
unsafe extern "C" fn ll_cind_check(
    mut pdu: *const uint8_t,
    mut len: uint8_t,
    mut c: *const ble_hw_conn,
    mut m: *mut ble_chmap,
) -> uint8_t {
    let mut p: *const uint8_t = pdu.offset(2 as ::core::ffi::c_int as isize);
    if bll.state as ::core::ffi::c_int != LL_ADV as ::core::ffi::c_int {
        return BDR_NOT_ADV as ::core::ffi::c_int as uint8_t;
    }
    if (len as ::core::ffi::c_uint)
        < (2 as ::core::ffi::c_uint).wrapping_add(34 as ::core::ffi::c_uint)
        || *pdu.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
            & 0xf as ::core::ffi::c_uint
            != 0x5 as ::core::ffi::c_uint
        || *pdu.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
            != 34 as ::core::ffi::c_uint
    {
        return BDR_FORMAT as ::core::ffi::c_int as uint8_t;
    }
    if *pdu.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
        >> 7 as ::core::ffi::c_int
        != bll.addr_rand as ::core::ffi::c_int
    {
        return BDR_RXADD as ::core::ffi::c_int as uint8_t;
    }
    if ble_eq(
        p.offset(6 as ::core::ffi::c_int as isize),
        &raw mut bll.addr as *mut uint8_t,
        6 as uint32_t,
    ) == 0
    {
        return BDR_ADVA as ::core::ffi::c_int as uint8_t;
    }
    if ll_params_ok(
        (*c).interval as uint32_t,
        (*c).latency as uint32_t,
        (*c).timeout as uint32_t,
    ) == 0
    {
        return BDR_PARAMS as ::core::ffi::c_int as uint8_t;
    }
    if ((*c).win_size as ::core::ffi::c_uint) < 1 as ::core::ffi::c_uint
        || (*c).win_size as ::core::ffi::c_uint > 8 as ::core::ffi::c_uint
        || (*c).win_size as ::core::ffi::c_int >= (*c).interval as ::core::ffi::c_int
    {
        return BDR_WINSIZE as ::core::ffi::c_int as uint8_t;
    }
    if (*c).win_offset as ::core::ffi::c_int > (*c).interval as ::core::ffi::c_int {
        return BDR_WINOFF as ::core::ffi::c_int as uint8_t;
    }
    if ((*c).hop as ::core::ffi::c_uint) < 5 as ::core::ffi::c_uint
        || (*c).hop as ::core::ffi::c_uint > 16 as ::core::ffi::c_uint
    {
        return BDR_HOP as ::core::ffi::c_int as uint8_t;
    }
    if ble_chmap_set(m, &raw const (*c).chm as *const uint8_t) == 0 {
        return BDR_CHM as ::core::ffi::c_int as uint8_t;
    }
    if (*c).aa == 0x8e89bed6 as uint32_t {
        return BDR_AA as ::core::ffi::c_int as uint8_t;
    }
    return BDR_OK as ::core::ffi::c_int as uint8_t;
}
unsafe extern "C" fn ll_conn_begin(
    mut c: *const ble_hw_conn,
    mut peer: *const uint8_t,
    mut peer_rand: uint8_t,
    mut central: uint8_t,
) {
    ble_zero(
        &raw mut bll.interval as *mut uint8_t,
        (&raw mut bll.ring as *mut uint8_t).offset_from(&raw mut bll.interval as *mut uint8_t)
            as isize as uint32_t,
    );
    bll.off = 0 as uint32_t;
    bll.rd = bll.off;
    bll.wr = bll.rd;
    bll.tx_paused = 0 as uint8_t;
    bll.enc_tx = bll.tx_paused;
    bll.enc_rx = bll.enc_tx;
    ble_cpy(
        &raw mut bll.chm as *mut uint8_t,
        &raw const (*c).chm as *const uint8_t,
        5 as uint32_t,
    );
    ble_cpy(
        &raw mut bll.peer as *mut uint8_t,
        peer as *const uint8_t,
        6 as uint32_t,
    );
    bll.peer_rand = peer_rand;
    bll.central = central;
    bll.interval = (*c).interval;
    bll.timeout = (*c).timeout;
    bll.win_size = (*c).win_size;
    bll.win_offset = (*c).win_offset;
    bll.last_evt = 0xffff as uint16_t;
    bll.max_rx = 27 as uint8_t;
    bll.max_tx = bll.max_rx;
    ble_zero(
        &raw mut bll.peer_len as *mut uint16_t as *mut uint8_t,
        ::core::mem::size_of::<[uint16_t; 4]>() as uint32_t,
    );
    bll.state = LL_CONN as ::core::ffi::c_int as uint8_t;
    bll.t_rx = ble_hw_time_us();
    bll.t_start = bll.t_rx;
}
unsafe extern "C" fn ble_ll_hw_connect_ind(
    mut pdu: *const uint8_t,
    mut len: uint8_t,
) -> ::core::ffi::c_int {
    let mut p: *const uint8_t = pdu.offset(2 as ::core::ffi::c_int as isize);
    let mut c: ble_hw_conn = ble_hw_conn {
        aa: 0,
        crc_init: 0,
        win_size: 0,
        win_offset: 0,
        interval: 0,
        latency: 0,
        timeout: 0,
        chm: [0; 5],
        hop: 0,
        sca: 0,
    };
    let mut m: ble_chmap = ble_chmap {
        used: [0; 37],
        n: 0,
    };
    let mut why: uint8_t = 0;
    if (len as ::core::ffi::c_uint)
        < (2 as ::core::ffi::c_uint).wrapping_add(34 as ::core::ffi::c_uint)
    {
        return 0 as ::core::ffi::c_int;
    }
    c.aa = ble_rd32(p.offset(12 as ::core::ffi::c_int as isize));
    c.crc_init = ble_rd24(p.offset(16 as ::core::ffi::c_int as isize));
    c.win_size = *p.offset(19 as ::core::ffi::c_int as isize);
    c.win_offset = ble_rd16(p.offset(20 as ::core::ffi::c_int as isize));
    c.interval = ble_rd16(p.offset(22 as ::core::ffi::c_int as isize));
    c.latency = ble_rd16(p.offset(24 as ::core::ffi::c_int as isize));
    c.timeout = ble_rd16(p.offset(26 as ::core::ffi::c_int as isize));
    ble_cpy(
        &raw mut c.chm as *mut uint8_t,
        p.offset(28 as ::core::ffi::c_int as isize),
        5 as uint32_t,
    );
    c.chm[4 as ::core::ffi::c_int as usize] = (c.chm[4 as ::core::ffi::c_int as usize]
        as ::core::ffi::c_uint
        & 0x1f as ::core::ffi::c_uint) as uint8_t;
    c.hop = (*p.offset(33 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
        & 0x1f as ::core::ffi::c_uint) as uint8_t;
    c.sca = (*p.offset(33 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
        >> 5 as ::core::ffi::c_int) as uint8_t;
    why = ll_cind_check(pdu, len, &raw mut c, &raw mut m);
    if why as ::core::ffi::c_int != BDR_OK as ::core::ffi::c_int {
        return 0 as ::core::ffi::c_int;
    }
    ll_conn_begin(
        &raw mut c,
        p as *const uint8_t,
        ((*pdu.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
            >> 6 as ::core::ffi::c_int) as ::core::ffi::c_uint
            & 1 as ::core::ffi::c_uint) as uint8_t,
        0 as uint8_t,
    );
    c.latency = 0 as uint16_t;
    ble_hw_conn_start(&raw mut c);
    ble_host_connected();
    return 1 as ::core::ffi::c_int;
}
unsafe extern "C" fn ll_ctrl(
    mut op: uint8_t,
    mut d: *const uint8_t,
    mut n: uint8_t,
) -> ::core::ffi::c_int {
    let mut i: uint8_t = 0;
    if bll.ctrl_n as ::core::ffi::c_uint >= 4 as ::core::ffi::c_uint {
        return 0 as ::core::ffi::c_int;
    }
    i = ((bll.ctrl_rd as ::core::ffi::c_int + bll.ctrl_n as ::core::ffi::c_int)
        as ::core::ffi::c_uint)
        .wrapping_rem(4 as ::core::ffi::c_uint) as uint8_t;
    bll.ctrl[i as usize][0 as ::core::ffi::c_int as usize] = op;
    ble_cpy(
        (&raw mut *(&raw mut bll.ctrl as *mut [uint8_t; 24]).offset(i as isize) as *mut uint8_t)
            .offset(1 as ::core::ffi::c_int as isize),
        d,
        n as uint32_t,
    );
    bll.ctrl_len[i as usize] =
        (n as ::core::ffi::c_uint).wrapping_add(1 as ::core::ffi::c_uint) as uint8_t;
    bll.ctrl_n = bll.ctrl_n.wrapping_add(1);
    ble_hw_tx_kick();
    return 1 as ::core::ffi::c_int;
}
unsafe extern "C" fn ll_unknown(mut op: uint8_t) {
    ll_ctrl(
        LL_UNKNOWN_RSP as ::core::ffi::c_int as uint8_t,
        &raw mut op,
        1 as uint8_t,
    );
}
unsafe extern "C" fn ll_reject(mut op: uint8_t, mut err: uint8_t) {
    let mut d: [uint8_t; 2] = [0; 2];
    d[0 as ::core::ffi::c_int as usize] = op;
    d[1 as ::core::ffi::c_int as usize] = err;
    if bll.feat_known as ::core::ffi::c_int != 0
        && bll.peer_feat as ::core::ffi::c_uint
            & (1 as ::core::ffi::c_uint) << 2 as ::core::ffi::c_int
            != 0
    {
        ll_ctrl(
            LL_REJECT_EXT_IND as ::core::ffi::c_int as uint8_t,
            &raw mut d as *mut uint8_t,
            2 as uint8_t,
        );
    } else {
        ll_ctrl(
            LL_REJECT_IND as ::core::ffi::c_int as uint8_t,
            (&raw mut d as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize),
            1 as uint8_t,
        );
    };
}
unsafe extern "C" fn ble_ll_tx_room() -> uint32_t {
    let mut used: uint32_t = bll.wr.wrapping_sub(bll.rd);
    if bll.state as ::core::ffi::c_int != LL_CONN as ::core::ffi::c_int
        || used.wrapping_add(4 as uint32_t) >= 1024 as uint32_t
    {
        return 0 as uint32_t;
    }
    return (1024 as uint32_t)
        .wrapping_sub(used)
        .wrapping_sub(4 as uint32_t);
}
unsafe extern "C" fn ble_ll_send(
    mut cid: uint16_t,
    mut p: *const uint8_t,
    mut n: uint16_t,
) -> ::core::ffi::c_int {
    let mut h: [uint8_t; 4] = [0; 4];
    let mut i: uint32_t = 0;
    if n as uint32_t > ble_ll_tx_room()
        || bll.lproc as ::core::ffi::c_int == P_TERM as ::core::ffi::c_int
    {
        return 0 as ::core::ffi::c_int;
    }
    ble_wr16(&raw mut h as *mut uint8_t, n as uint32_t);
    ble_wr16(
        (&raw mut h as *mut uint8_t).offset(2 as ::core::ffi::c_int as isize),
        cid as uint32_t,
    );
    i = 0 as uint32_t;
    while i < 4 as uint32_t {
        bll.ring
            [(bll.wr.wrapping_add(i) & (1024 as uint32_t).wrapping_sub(1 as uint32_t)) as usize] =
            h[i as usize];
        i = i.wrapping_add(1);
    }
    i = 0 as uint32_t;
    while i < n as uint32_t {
        bll.ring[(bll.wr.wrapping_add(4 as uint32_t).wrapping_add(i)
            & (1024 as uint32_t).wrapping_sub(1 as uint32_t)) as usize] = *p.offset(i as isize);
        i = i.wrapping_add(1);
    }
    bll.wr = (bll.wr as ::core::ffi::c_uint)
        .wrapping_add((4 as ::core::ffi::c_uint).wrapping_add(n as ::core::ffi::c_uint))
        as uint32_t as uint32_t;
    cid as ::core::ffi::c_uint >= 4 as ::core::ffi::c_uint
        && cid as ::core::ffi::c_uint <= 6 as ::core::ffi::c_uint;
    ble_hw_tx_kick();
    return 1 as ::core::ffi::c_int;
}
unsafe extern "C" fn ll_head_len() -> uint32_t {
    return (4 as uint32_t).wrapping_add(
        bll.ring[(bll.rd & (1024 as uint32_t).wrapping_sub(1 as uint32_t)) as usize] as uint32_t
            | (bll.ring[(bll.rd.wrapping_add(1 as uint32_t)
                & (1024 as uint32_t).wrapping_sub(1 as uint32_t)) as usize]
                as uint32_t)
                << 8 as ::core::ffi::c_int,
    );
}
unsafe extern "C" fn ll_data_ready() -> ::core::ffi::c_int {
    if bll.tx_paused != 0 {
        return 0 as ::core::ffi::c_int;
    }
    return (bll.rd != bll.wr) as ::core::ffi::c_int;
}
unsafe extern "C" fn ble_ll_hw_tx(mut pdu: *mut uint8_t) -> uint16_t {
    let mut n: uint32_t = 0;
    let mut i: uint32_t = 0;
    let mut room: uint32_t = bll.max_tx as uint32_t;
    if bll.state as ::core::ffi::c_int != LL_CONN as ::core::ffi::c_int {
        return 0 as uint16_t;
    }
    if bll.ctrl_n != 0 {
        n = bll.ctrl_len[bll.ctrl_rd as usize] as uint32_t;
        *pdu.offset(0 as ::core::ffi::c_int as isize) = 3 as uint8_t;
        ble_cpy(
            pdu.offset(2 as ::core::ffi::c_int as isize),
            &raw mut *(&raw mut bll.ctrl as *mut [uint8_t; 24]).offset(bll.ctrl_rd as isize)
                as *mut uint8_t,
            n,
        );
        if *pdu.offset(2 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
            == LL_TERMINATE_IND as ::core::ffi::c_int
        {
            bll.term_seq = (bll.handed as ::core::ffi::c_uint)
                .wrapping_add(1 as ::core::ffi::c_uint) as uint8_t;
            bll.term_out = 1 as uint8_t;
        }
        bll.ctrl_rd = (bll.ctrl_rd as ::core::ffi::c_uint)
            .wrapping_add(1 as ::core::ffi::c_uint)
            .wrapping_rem(4 as ::core::ffi::c_uint) as uint8_t;
        bll.ctrl_n = bll.ctrl_n.wrapping_sub(1);
    } else if ll_data_ready() != 0 {
        let mut total: uint32_t = ll_head_len();
        n = ble_min(total.wrapping_sub(bll.off), room);
        *pdu.offset(0 as ::core::ffi::c_int as isize) = (if bll.off != 0 {
            1 as ::core::ffi::c_uint
        } else {
            2 as ::core::ffi::c_uint
        }) as uint8_t;
        i = 0 as uint32_t;
        while i < n {
            *pdu.offset((2 as uint32_t).wrapping_add(i) as isize) =
                bll.ring[(bll.rd.wrapping_add(bll.off).wrapping_add(i)
                    & (1024 as uint32_t).wrapping_sub(1 as uint32_t))
                    as usize];
            i = i.wrapping_add(1);
        }
        bll.off = bll.off.wrapping_add(n);
        if bll.off == total {
            bll.rd = bll.rd.wrapping_add(total);
            bll.off = 0 as uint32_t;
        }
    } else {
        return 0 as uint16_t;
    }
    if bll.ctrl_n as ::core::ffi::c_int != 0 || ll_data_ready() != 0 {
        let ref mut fresh24 = *pdu.offset(0 as ::core::ffi::c_int as isize);
        *fresh24 = (*fresh24 as ::core::ffi::c_uint | 0x10 as ::core::ffi::c_uint) as uint8_t;
    }
    *pdu.offset(1 as ::core::ffi::c_int as isize) = n as uint8_t;
    if bll.enc_tx != 0 {
        ble_ccm_encrypt(
            &raw mut bll.ccm_tx,
            *pdu.offset(0 as ::core::ffi::c_int as isize),
            pdu.offset(2 as ::core::ffi::c_int as isize),
            n as uint8_t,
        );
        *pdu.offset(1 as ::core::ffi::c_int as isize) = n.wrapping_add(4 as uint32_t) as uint8_t;
    }
    bll.handed = bll.handed.wrapping_add(1);
    return (2 as ::core::ffi::c_uint)
        .wrapping_add(*pdu.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint)
        as uint16_t;
}
unsafe extern "C" fn ble_ll_hw_tx_pending() -> ::core::ffi::c_int {
    return (bll.state as ::core::ffi::c_int == LL_CONN as ::core::ffi::c_int
        && (bll.ctrl_n as ::core::ffi::c_int != 0 || ll_data_ready() != 0))
        as ::core::ffi::c_int;
}
unsafe extern "C" fn ble_ll_hw_tx_acked() {
    if bll.state as ::core::ffi::c_int != LL_CONN as ::core::ffi::c_int
        || bll.acked as ::core::ffi::c_int == bll.handed as ::core::ffi::c_int
    {
        return;
    }
    bll.acked = bll.acked.wrapping_add(1);
    if bll.term_out as ::core::ffi::c_int != 0
        && bll.acked as ::core::ffi::c_int == bll.term_seq as ::core::ffi::c_int
    {
        ll_close_by(
            BLE_ERR_LOCAL_HOST as ::core::ffi::c_int as uint8_t,
            BDC_LOCAL as ::core::ffi::c_int as uint8_t,
        );
    }
}
unsafe extern "C" fn ble_ll_disconnect(mut reason: uint8_t) {
    if bll.state as ::core::ffi::c_int != LL_CONN as ::core::ffi::c_int
        || bll.lproc as ::core::ffi::c_int == P_TERM as ::core::ffi::c_int
    {
        return;
    }
    bll.ctrl_n = 0 as uint8_t;
    bll.rd = bll.wr;
    bll.off = 0 as uint32_t;
    bll.lproc = P_TERM as ::core::ffi::c_int as uint8_t;
    bll.lproc_t = ble_hw_time_us();
    ll_ctrl(
        LL_TERMINATE_IND as ::core::ffi::c_int as uint8_t,
        &raw mut reason,
        1 as uint8_t,
    );
}
static mut bscan: C2RustUnnamed_8 = C2RustUnnamed_8 {
    pdu: [[0; 39]; 16],
    len: [0; 16],
    rssi: [0; 16],
    w: 0,
    r: 0,
};
unsafe extern "C" fn ll_scan_start() {
    let mut s: ble_hw_scan = ble_hw_scan {
        interval: 0,
        window: 0,
        active: 0,
        own_rand: 0,
        own: ::core::ptr::null::<uint8_t>(),
    };
    s.interval = 64 as uint16_t;
    s.window = 60 as uint16_t;
    s.active = 1 as uint8_t;
    s.own = &raw mut bll.addr as *mut uint8_t;
    s.own_rand = bll.addr_rand;
    bll.state = LL_SCAN as ::core::ffi::c_int as uint8_t;
    ble_hw_scan_start(&raw mut s);
}
unsafe extern "C" fn ble_ll_scanning() -> ::core::ffi::c_int {
    return (bll.state as ::core::ffi::c_int == LL_SCAN as ::core::ffi::c_int)
        as ::core::ffi::c_int;
}
unsafe extern "C" fn ble_ll_hw_adv_report(
    mut pdu: *const uint8_t,
    mut len: uint8_t,
    mut rssi: uint16_t,
    mut ch: uint8_t,
) {
    let mut i: uint32_t = 0;
    let mut t: uint32_t =
        *pdu.offset(0 as ::core::ffi::c_int as isize) as uint32_t & 0xf as uint32_t;
    if bll.state as ::core::ffi::c_int != LL_SCAN as ::core::ffi::c_int
        || (len as ::core::ffi::c_uint) < 8 as ::core::ffi::c_uint
        || len as ::core::ffi::c_uint
            > (2 as ::core::ffi::c_uint).wrapping_add(37 as ::core::ffi::c_uint)
    {
        return;
    }
    if t != 0 as uint32_t && t != 0x4 as uint32_t {
        return;
    }
    if ::core::ptr::read_volatile(&raw const bscan.w)
        .wrapping_sub(::core::ptr::read_volatile(&raw const bscan.r))
        >= 16 as uint32_t
    {
        return;
    }
    t == 0 as uint32_t;
    i = ::core::ptr::read_volatile(&raw const bscan.w)
        & (16 as uint32_t).wrapping_sub(1 as uint32_t);
    ble_cpy(
        &raw mut *(&raw mut bscan.pdu as *mut [uint8_t; 39]).offset(i as isize) as *mut uint8_t,
        pdu,
        len as uint32_t,
    );
    bscan.len[i as usize] = len;
    bscan.rssi[i as usize] = rssi;
    fm1_ble_compiler_barrier();
    ::core::ptr::write_volatile(
        &raw mut bscan.w as *mut uint32_t,
        ::core::ptr::read_volatile::<uint32_t>(&raw const bscan.w as *const uint32_t)
            .wrapping_add(1),
    );
}
unsafe extern "C" fn ble_ll_scan_take(mut pdu: *mut uint8_t, mut rssi: *mut uint16_t) -> uint8_t {
    let mut i: uint32_t = 0;
    let mut n: uint8_t = 0;
    if ::core::ptr::read_volatile(&raw const bscan.r)
        == ::core::ptr::read_volatile(&raw const bscan.w)
    {
        return 0 as uint8_t;
    }
    fm1_ble_compiler_barrier();
    i = ::core::ptr::read_volatile(&raw const bscan.r)
        & (16 as uint32_t).wrapping_sub(1 as uint32_t);
    n = bscan.len[i as usize];
    ble_cpy(
        pdu,
        &raw mut *(&raw mut bscan.pdu as *mut [uint8_t; 39]).offset(i as isize) as *mut uint8_t,
        n as uint32_t,
    );
    *rssi = bscan.rssi[i as usize];
    fm1_ble_compiler_barrier();
    ::core::ptr::write_volatile(
        &raw mut bscan.r as *mut uint32_t,
        ::core::ptr::read_volatile::<uint32_t>(&raw const bscan.r as *const uint32_t)
            .wrapping_add(1),
    );
    return n;
}
unsafe extern "C" fn ble_ll_scan(mut on: ::core::ffi::c_int) {
    bll.scan_want = (if on != 0 {
        1 as ::core::ffi::c_uint
    } else {
        0 as ::core::ffi::c_uint
    }) as uint8_t;
    if on != 0
        && bll.enabled as ::core::ffi::c_int != 0
        && bll.state as ::core::ffi::c_int == LL_ADV as ::core::ffi::c_int
    {
        ble_hw_adv_stop();
        ll_scan_start();
    } else if on != 0
        && bll.enabled as ::core::ffi::c_int != 0
        && bll.state as ::core::ffi::c_int == LL_OFF as ::core::ffi::c_int
    {
        ll_scan_start();
    } else if on == 0 && bll.state as ::core::ffi::c_int == LL_SCAN as ::core::ffi::c_int {
        ble_hw_scan_stop();
        bll.state = LL_OFF as ::core::ffi::c_int as uint8_t;
        if bll.enabled != 0 {
            ll_adv_start();
        }
    }
}
static mut llc: C2RustUnnamed_9 = C2RustUnnamed_9 {
    cind: [0; 36],
    c: ble_hw_conn {
        aa: 0,
        crc_init: 0,
        win_size: 0,
        win_offset: 0,
        interval: 0,
        latency: 0,
        timeout: 0,
        chm: [0; 5],
        hop: 0,
        sca: 0,
    },
    peer: [0; 6],
    peer_rand: 0,
    upd_want: 0,
    upd_interval: 0,
    upd_timeout: 0,
    enc_want: 0,
    ltk: [0; 16],
    rand: [0; 8],
    skdm: [0; 8],
    ivm: [0; 4],
    ediv: 0,
    pausing: 0,
    held: [0; 27],
    held_n: 0,
};
unsafe extern "C" fn llc_rand32() -> uint32_t {
    let mut b: [uint8_t; 4] = [0; 4];
    ble_hw_rand(&raw mut b as *mut uint8_t, 4 as uint8_t);
    return ble_rd32(&raw mut b as *mut uint8_t);
}
unsafe extern "C" fn ble_ll_initiating() -> ::core::ffi::c_int {
    return (bll.state as ::core::ffi::c_int == LL_INIT as ::core::ffi::c_int)
        as ::core::ffi::c_int;
}
unsafe extern "C" fn ble_ll_central() -> ::core::ffi::c_int {
    return (bll.state as ::core::ffi::c_int == LL_CONN as ::core::ffi::c_int
        && bll.central as ::core::ffi::c_int != 0) as ::core::ffi::c_int;
}
unsafe extern "C" fn llc_cind(mut peer: *const uint8_t, mut peer_rand: uint8_t) {
    static mut ALL: [uint8_t; 5] = [
        0xff as ::core::ffi::c_int as uint8_t,
        0xff as ::core::ffi::c_int as uint8_t,
        0xff as ::core::ffi::c_int as uint8_t,
        0xff as ::core::ffi::c_int as uint8_t,
        0x1f as ::core::ffi::c_int as uint8_t,
    ];
    let mut c: *mut ble_hw_conn = &raw mut llc.c;
    let mut p: *mut uint8_t = &raw mut llc.cind as *mut uint8_t;
    let mut r: uint32_t = 0;
    let mut k: uint32_t = 0;
    let mut iv: uint32_t = 9 as uint32_t;
    k = 1 as uint32_t;
    (*c).aa = llc_rand32();
    while ble_aa_valid((*c).aa) == 0 {
        (*c).aa = llc_rand32() ^ k.wrapping_mul(0x9e3779b1 as uint32_t);
        k = k.wrapping_add(1);
    }
    (*c).crc_init = llc_rand32() & 0xffffff as uint32_t;
    r = llc_rand32();
    (*c).win_size = 2 as uint8_t;
    (*c).win_offset = iv
        .wrapping_div(2 as uint32_t)
        .wrapping_add(r.wrapping_rem(iv.wrapping_sub(iv.wrapping_div(2 as uint32_t))))
        as uint16_t;
    (*c).interval = iv as uint16_t;
    (*c).latency = 0 as uint16_t;
    (*c).timeout = 200 as uint16_t;
    ble_cpy(
        &raw mut (*c).chm as *mut uint8_t,
        &raw const ALL as *const uint8_t,
        5 as uint32_t,
    );
    (*c).hop = (5 as uint32_t)
        .wrapping_add((r >> 8 as ::core::ffi::c_int).wrapping_rem(12 as uint32_t))
        as uint8_t;
    (*c).sca = 0 as uint8_t;
    *p.offset(0 as ::core::ffi::c_int as isize) = (0x5 as ::core::ffi::c_uint
        | ((bll.addr_rand as ::core::ffi::c_int) << 6 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | (peer_rand as ::core::ffi::c_uint & 1 as ::core::ffi::c_uint) << 7 as ::core::ffi::c_int)
        as uint8_t;
    *p.offset(1 as ::core::ffi::c_int as isize) = 34 as uint8_t;
    ble_cpy(
        p.offset(2 as ::core::ffi::c_int as isize),
        &raw mut bll.addr as *mut uint8_t,
        6 as uint32_t,
    );
    ble_cpy(
        p.offset(8 as ::core::ffi::c_int as isize),
        peer as *const uint8_t,
        6 as uint32_t,
    );
    *p.offset(14 as ::core::ffi::c_int as isize) = (*c).aa as uint8_t;
    *p.offset(15 as ::core::ffi::c_int as isize) = ((*c).aa >> 8 as ::core::ffi::c_int) as uint8_t;
    *p.offset(16 as ::core::ffi::c_int as isize) = ((*c).aa >> 16 as ::core::ffi::c_int) as uint8_t;
    *p.offset(17 as ::core::ffi::c_int as isize) = ((*c).aa >> 24 as ::core::ffi::c_int) as uint8_t;
    *p.offset(18 as ::core::ffi::c_int as isize) = (*c).crc_init as uint8_t;
    *p.offset(19 as ::core::ffi::c_int as isize) =
        ((*c).crc_init >> 8 as ::core::ffi::c_int) as uint8_t;
    *p.offset(20 as ::core::ffi::c_int as isize) =
        ((*c).crc_init >> 16 as ::core::ffi::c_int) as uint8_t;
    *p.offset(21 as ::core::ffi::c_int as isize) = (*c).win_size;
    ble_wr16(
        p.offset(22 as ::core::ffi::c_int as isize),
        (*c).win_offset as uint32_t,
    );
    ble_wr16(
        p.offset(24 as ::core::ffi::c_int as isize),
        (*c).interval as uint32_t,
    );
    ble_wr16(
        p.offset(26 as ::core::ffi::c_int as isize),
        (*c).latency as uint32_t,
    );
    ble_wr16(
        p.offset(28 as ::core::ffi::c_int as isize),
        (*c).timeout as uint32_t,
    );
    ble_cpy(
        p.offset(30 as ::core::ffi::c_int as isize),
        &raw mut (*c).chm as *mut uint8_t,
        5 as uint32_t,
    );
    *p.offset(35 as ::core::ffi::c_int as isize) = ((*c).hop as ::core::ffi::c_int
        | ((*c).sca as ::core::ffi::c_int) << 5 as ::core::ffi::c_int)
        as uint8_t;
}
unsafe extern "C" fn ble_ll_connect(
    mut peer: *const uint8_t,
    mut peer_rand: uint8_t,
) -> ::core::ffi::c_int {
    let mut in_0: ble_hw_init = ble_hw_init {
        interval: 0,
        window: 0,
        cind: ::core::ptr::null::<uint8_t>(),
        conn: ble_hw_conn {
            aa: 0,
            crc_init: 0,
            win_size: 0,
            win_offset: 0,
            interval: 0,
            latency: 0,
            timeout: 0,
            chm: [0; 5],
            hop: 0,
            sca: 0,
        },
    };
    if bll.enabled == 0 || bll.state as ::core::ffi::c_int == LL_CONN as ::core::ffi::c_int {
        return 0 as ::core::ffi::c_int;
    }
    if bll.state as ::core::ffi::c_int == LL_ADV as ::core::ffi::c_int {
        ble_hw_adv_stop();
    } else if bll.state as ::core::ffi::c_int == LL_SCAN as ::core::ffi::c_int {
        ble_hw_scan_stop();
    } else if bll.state as ::core::ffi::c_int == LL_INIT as ::core::ffi::c_int {
        ble_hw_init_stop();
    }
    llc_cind(peer, peer_rand);
    ble_cpy(
        &raw mut llc.peer as *mut uint8_t,
        peer as *const uint8_t,
        6 as uint32_t,
    );
    llc.peer_rand = (peer_rand as ::core::ffi::c_uint & 1 as ::core::ffi::c_uint) as uint8_t;
    in_0.interval = 64 as uint16_t;
    in_0.window = 60 as uint16_t;
    in_0.cind = &raw mut llc.cind as *mut uint8_t;
    in_0.conn = llc.c;
    bll.state = LL_INIT as ::core::ffi::c_int as uint8_t;
    ble_hw_init_start(&raw mut in_0);
    return 1 as ::core::ffi::c_int;
}
unsafe extern "C" fn ble_ll_connect_cancel() {
    if bll.state as ::core::ffi::c_int != LL_INIT as ::core::ffi::c_int {
        return;
    }
    ble_hw_init_stop();
    bll.state = LL_OFF as ::core::ffi::c_int as uint8_t;
    ll_idle();
}
unsafe extern "C" fn ble_ll_hw_master_start() {
    if bll.state as ::core::ffi::c_int != LL_INIT as ::core::ffi::c_int {
        return;
    }
    ll_conn_begin(
        &raw mut llc.c,
        &raw mut llc.peer as *mut uint8_t as *const uint8_t,
        llc.peer_rand,
        1 as uint8_t,
    );
    llc.upd_want = 0 as uint8_t;
    llc.held_n = 0 as uint8_t;
    llc.pausing = llc.held_n;
    llc.enc_want = llc.pausing;
    ble_host_connected();
}
unsafe extern "C" fn llc_update(
    mut interval: uint16_t,
    mut timeout: uint16_t,
    mut now: uint32_t,
) -> ::core::ffi::c_int {
    let mut d: [uint8_t; 11] = [0; 11];
    let mut instant: uint16_t = (bll.last_evt as uint32_t)
        .wrapping_add(8 as uint32_t)
        .wrapping_add(llc_rand32().wrapping_rem(4 as uint32_t))
        as uint16_t;
    if bll.lproc as ::core::ffi::c_int != P_NONE as ::core::ffi::c_int
        || bll.upd_pending as ::core::ffi::c_int != 0
        || bll.chm_pending as ::core::ffi::c_int != 0
    {
        return 0 as ::core::ffi::c_int;
    }
    d[0 as ::core::ffi::c_int as usize] = 1 as uint8_t;
    ble_wr16(
        (&raw mut d as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize),
        (interval as uint32_t).wrapping_div(2 as uint32_t),
    );
    ble_wr16(
        (&raw mut d as *mut uint8_t).offset(3 as ::core::ffi::c_int as isize),
        interval as uint32_t,
    );
    ble_wr16(
        (&raw mut d as *mut uint8_t).offset(5 as ::core::ffi::c_int as isize),
        0 as uint32_t,
    );
    ble_wr16(
        (&raw mut d as *mut uint8_t).offset(7 as ::core::ffi::c_int as isize),
        timeout as uint32_t,
    );
    ble_wr16(
        (&raw mut d as *mut uint8_t).offset(9 as ::core::ffi::c_int as isize),
        instant as uint32_t,
    );
    if ll_ctrl(
        LL_CONNECTION_UPDATE_IND as ::core::ffi::c_int as uint8_t,
        &raw mut d as *mut uint8_t,
        11 as uint8_t,
    ) == 0
    {
        return 0 as ::core::ffi::c_int;
    }
    bll.upd.win_size = 1 as uint8_t;
    bll.upd.win_offset =
        (interval as ::core::ffi::c_uint).wrapping_div(2 as ::core::ffi::c_uint) as uint16_t;
    bll.upd.interval = interval;
    bll.upd.latency = 0 as uint16_t;
    bll.upd.timeout = timeout;
    bll.upd.instant = instant;
    bll.upd_pending = 1 as uint8_t;
    bll.lproc = P_UPD as ::core::ffi::c_int as uint8_t;
    bll.lproc_t = now;
    ble_hw_conn_update(&raw mut bll.upd);
    return 1 as ::core::ffi::c_int;
}
unsafe extern "C" fn ble_ll_conn_update(
    mut imin: uint16_t,
    mut imax: uint16_t,
    mut timeout: uint16_t,
) -> ::core::ffi::c_int {
    let mut iv: uint16_t = (if (9 as ::core::ffi::c_uint) < imin as ::core::ffi::c_uint {
        imin as ::core::ffi::c_uint
    } else if 9 as ::core::ffi::c_uint > imax as ::core::ffi::c_uint {
        imax as ::core::ffi::c_uint
    } else {
        9 as ::core::ffi::c_uint
    }) as uint16_t;
    if ble_ll_central() == 0
        || (imin as ::core::ffi::c_uint) < 6 as ::core::ffi::c_uint
        || imin as ::core::ffi::c_int > imax as ::core::ffi::c_int
        || ll_params_ok(iv as uint32_t, 0 as uint32_t, timeout as uint32_t) == 0
    {
        return 0 as ::core::ffi::c_int;
    }
    if llc_update(iv, timeout, ble_hw_time_us()) != 0 {
        return 1 as ::core::ffi::c_int;
    }
    llc.upd_want = 1 as uint8_t;
    llc.upd_interval = iv;
    llc.upd_timeout = timeout;
    return 0 as ::core::ffi::c_int;
}
unsafe extern "C" fn ble_ll_start_enc(
    mut ltk: *const uint8_t,
    mut rand: *const uint8_t,
    mut ediv: uint16_t,
) {
    if ble_ll_central() == 0 {
        return;
    }
    ble_cpy(
        &raw mut llc.ltk as *mut uint8_t,
        ltk as *const uint8_t,
        16 as uint32_t,
    );
    ble_cpy(
        &raw mut llc.rand as *mut uint8_t,
        rand as *const uint8_t,
        8 as uint32_t,
    );
    llc.ediv = ediv;
    llc.enc_want = 1 as uint8_t;
}
unsafe extern "C" fn llc_enc_req(mut now: uint32_t) -> ::core::ffi::c_int {
    let mut d: [uint8_t; 22] = [0; 22];
    ble_cpy(
        &raw mut d as *mut uint8_t,
        &raw mut llc.rand as *mut uint8_t,
        8 as uint32_t,
    );
    ble_wr16(
        (&raw mut d as *mut uint8_t).offset(8 as ::core::ffi::c_int as isize),
        llc.ediv as uint32_t,
    );
    ble_hw_rand(&raw mut llc.skdm as *mut uint8_t, 8 as uint8_t);
    ble_hw_rand(&raw mut llc.ivm as *mut uint8_t, 4 as uint8_t);
    ble_cpy(
        (&raw mut d as *mut uint8_t).offset(10 as ::core::ffi::c_int as isize),
        &raw mut llc.skdm as *mut uint8_t,
        8 as uint32_t,
    );
    ble_cpy(
        (&raw mut d as *mut uint8_t).offset(18 as ::core::ffi::c_int as isize),
        &raw mut llc.ivm as *mut uint8_t,
        4 as uint32_t,
    );
    if ll_ctrl(
        LL_ENC_REQ as ::core::ffi::c_int as uint8_t,
        &raw mut d as *mut uint8_t,
        22 as uint8_t,
    ) == 0
    {
        return 0 as ::core::ffi::c_int;
    }
    llc.enc_want = 0 as uint8_t;
    bll.enc_tx = 0 as uint8_t;
    bll.enc_rx = bll.enc_tx;
    bll.tx_paused = 1 as uint8_t;
    bll.lproc = P_ENC as ::core::ffi::c_int as uint8_t;
    bll.lproc_t = now;
    return 1 as ::core::ffi::c_int;
}
unsafe extern "C" fn llc_pause_req(mut now: uint32_t) -> ::core::ffi::c_int {
    if ll_ctrl(
        LL_PAUSE_ENC_REQ as ::core::ffi::c_int as uint8_t,
        &raw mut llc.ivm as *mut uint8_t,
        0 as uint8_t,
    ) == 0
    {
        return 0 as ::core::ffi::c_int;
    }
    llc.enc_want = 0 as uint8_t;
    llc.pausing = 1 as uint8_t;
    bll.tx_paused = 1 as uint8_t;
    bll.lproc = P_ENC as ::core::ffi::c_int as uint8_t;
    bll.lproc_t = now;
    return 1 as ::core::ffi::c_int;
}
unsafe extern "C" fn llc_pause_rsp() {
    let mut d: [uint8_t; 1] = [0; 1];
    llc.pausing = 0 as uint8_t;
    bll.enc_tx = 0 as uint8_t;
    bll.enc_rx = bll.enc_tx;
    if ll_ctrl(
        LL_PAUSE_ENC_RSP as ::core::ffi::c_int as uint8_t,
        &raw mut d as *mut uint8_t,
        0 as uint8_t,
    ) == 0
        || llc_enc_req(ble_hw_time_us()) == 0
    {
        llc_enc_failed(BLE_ERR_UNSPECIFIED as ::core::ffi::c_int as uint8_t);
    }
}
unsafe extern "C" fn llc_enc_rsp(mut p: *const uint8_t) {
    let mut skd: [uint8_t; 16] = [0; 16];
    let mut i: uint8_t = 0;
    i = 0 as uint8_t;
    while (i as ::core::ffi::c_uint) < 8 as ::core::ffi::c_uint {
        skd[i as usize] = *p.offset(
            (1 as ::core::ffi::c_int + 7 as ::core::ffi::c_int - i as ::core::ffi::c_int) as isize,
        );
        skd[(8 as ::core::ffi::c_int + i as ::core::ffi::c_int) as usize] =
            llc.skdm[(7 as ::core::ffi::c_int - i as ::core::ffi::c_int) as usize];
        i = i.wrapping_add(1);
    }
    i = 0 as uint8_t;
    while (i as ::core::ffi::c_uint) < 16 as ::core::ffi::c_uint {
        bll.ccm_tx.key[i as usize] =
            llc.ltk[(15 as ::core::ffi::c_int - i as ::core::ffi::c_int) as usize];
        i = i.wrapping_add(1);
    }
    ble_aes128(
        &raw mut bll.ccm_tx.key as *mut uint8_t as *const uint8_t,
        &raw mut skd as *mut uint8_t as *const uint8_t,
        &raw mut bll.ccm_tx.key as *mut uint8_t,
    );
    ble_cpy(
        &raw mut bll.ccm_tx.iv as *mut uint8_t,
        &raw mut llc.ivm as *mut uint8_t,
        4 as uint32_t,
    );
    ble_cpy(
        (&raw mut bll.ccm_tx.iv as *mut uint8_t).offset(4 as ::core::ffi::c_int as isize),
        p.offset(9 as ::core::ffi::c_int as isize),
        4 as uint32_t,
    );
    bll.ccm_tx.ctr = 0 as uint32_t;
    bll.ccm_tx.ctr_hi = 0 as uint8_t;
    bll.ccm_rx = bll.ccm_tx;
    bll.ccm_tx.dir = 1 as uint8_t;
    bll.ccm_rx.dir = 0 as uint8_t;
}
unsafe extern "C" fn llc_enc_failed(mut err: uint8_t) {
    bll.lproc = P_NONE as ::core::ffi::c_int as uint8_t;
    bll.tx_paused = 0 as uint8_t;
    if llc.pausing != 0 {
        llc.pausing = 0 as uint8_t;
    } else {
        bll.enc_tx = 0 as uint8_t;
        bll.enc_rx = bll.enc_tx;
    }
    ble_host_enc_failed(err);
}
unsafe extern "C" fn llc_start_procs(mut now: uint32_t) {
    let mut d: [uint8_t; 8] = [0; 8];
    if llc.held_n != 0 {
        d[0 as ::core::ffi::c_int as usize] = llc.held_n;
        llc.held_n = 0 as uint8_t;
        ll_rx_ctrl(
            &raw mut llc.held as *mut uint8_t,
            d[0 as ::core::ffi::c_int as usize],
        );
    }
    if bll.ver_sent == 0 {
        if ll_version_send() != 0 {
            bll.lproc = P_VER as ::core::ffi::c_int as uint8_t;
            bll.lproc_t = now;
        }
        return;
    }
    if bll.feat_known == 0 {
        ble_zero(&raw mut d as *mut uint8_t, 8 as uint32_t);
        d[0 as ::core::ffi::c_int as usize] =
            ((if 1 as ::core::ffi::c_int != 0 && fm1_ble_pairing_allowed() != 0 {
                (1 as ::core::ffi::c_uint) << 0 as ::core::ffi::c_int
                    | (1 as ::core::ffi::c_uint) << 4 as ::core::ffi::c_int
            } else {
                0 as ::core::ffi::c_uint
            }) | (1 as ::core::ffi::c_uint) << 1 as ::core::ffi::c_int
                | (1 as ::core::ffi::c_uint) << 2 as ::core::ffi::c_int
                | (1 as ::core::ffi::c_uint) << 3 as ::core::ffi::c_int
                | (if 251 as ::core::ffi::c_uint > 27 as ::core::ffi::c_uint {
                    (1 as ::core::ffi::c_uint) << 5 as ::core::ffi::c_int
                } else {
                    0 as ::core::ffi::c_uint
                })) as uint8_t;
        if ll_ctrl(
            LL_FEATURE_REQ as ::core::ffi::c_int as uint8_t,
            &raw mut d as *mut uint8_t,
            8 as uint8_t,
        ) != 0
        {
            bll.lproc = P_FEAT as ::core::ffi::c_int as uint8_t;
            bll.lproc_t = now;
        }
        return;
    }
    if 251 as ::core::ffi::c_uint > 27 as ::core::ffi::c_uint
        && bll.len_done == 0
        && bll.peer_feat as ::core::ffi::c_uint
            & (1 as ::core::ffi::c_uint) << 5 as ::core::ffi::c_int
            != 0
    {
        ll_our_lengths(&raw mut d as *mut uint8_t);
        if ll_ctrl(
            LL_LENGTH_REQ as ::core::ffi::c_int as uint8_t,
            &raw mut d as *mut uint8_t,
            8 as uint8_t,
        ) != 0
        {
            bll.lproc = P_LEN as ::core::ffi::c_int as uint8_t;
            bll.lproc_t = now;
        }
        return;
    }
    if llc.enc_want != 0 {
        if bll.enc_tx != 0 {
            llc_pause_req(now);
        } else {
            llc_enc_req(now);
        }
        return;
    }
    if llc.upd_want as ::core::ffi::c_int != 0
        && llc_update(llc.upd_interval, llc.upd_timeout, now) != 0
    {
        llc.upd_want = 0 as uint8_t;
    }
}
unsafe extern "C" fn llc_rx_ctrl(
    mut op: uint8_t,
    mut p: *const uint8_t,
    mut n: uint8_t,
) -> ::core::ffi::c_int {
    let mut d: [uint8_t; 8] = [0; 8];
    if bll.lproc as ::core::ffi::c_int == P_ENC as ::core::ffi::c_int
        && op as ::core::ffi::c_int != LL_ENC_RSP as ::core::ffi::c_int
        && op as ::core::ffi::c_int != LL_START_ENC_REQ as ::core::ffi::c_int
        && op as ::core::ffi::c_int != LL_START_ENC_RSP as ::core::ffi::c_int
        && op as ::core::ffi::c_int != LL_PAUSE_ENC_RSP as ::core::ffi::c_int
        && op as ::core::ffi::c_int != LL_REJECT_IND as ::core::ffi::c_int
        && op as ::core::ffi::c_int != LL_REJECT_EXT_IND as ::core::ffi::c_int
        && op as ::core::ffi::c_int != LL_UNKNOWN_RSP as ::core::ffi::c_int
        && op as ::core::ffi::c_int != LL_TERMINATE_IND as ::core::ffi::c_int
        && n as usize <= ::core::mem::size_of::<[uint8_t; 27]>() as usize
    {
        ble_cpy(&raw mut llc.held as *mut uint8_t, p, n as uint32_t);
        llc.held_n = n;
        return 1 as ::core::ffi::c_int;
    }
    match op as ::core::ffi::c_int {
        0 | 1 | 3 | 24 | 8 => {
            ll_unknown(op);
            return 1 as ::core::ffi::c_int;
        }
        12 => return 0 as ::core::ffi::c_int,
        9 => return 0 as ::core::ffi::c_int,
        21 => return 0 as ::core::ffi::c_int,
        14 => {
            ll_features(
                LL_FEATURE_RSP as ::core::ffi::c_int as uint8_t,
                *p.offset(1 as ::core::ffi::c_int as isize),
            );
            return 1 as ::core::ffi::c_int;
        }
        22 => {
            ble_zero(&raw mut d as *mut uint8_t, 4 as uint32_t);
            ll_ctrl(
                LL_PHY_UPDATE_IND as ::core::ffi::c_int as uint8_t,
                &raw mut d as *mut uint8_t,
                4 as uint8_t,
            );
            return 1 as ::core::ffi::c_int;
        }
        15 => {
            if ll_params_ok(
                ble_rd16(p.offset(3 as ::core::ffi::c_int as isize)) as uint32_t,
                ble_rd16(p.offset(5 as ::core::ffi::c_int as isize)) as uint32_t,
                ble_rd16(p.offset(7 as ::core::ffi::c_int as isize)) as uint32_t,
            ) == 0
                || ble_rd16(p.offset(1 as ::core::ffi::c_int as isize)) as ::core::ffi::c_int
                    > ble_rd16(p.offset(3 as ::core::ffi::c_int as isize)) as ::core::ffi::c_int
                || (ble_rd16(p.offset(1 as ::core::ffi::c_int as isize)) as ::core::ffi::c_uint)
                    < 6 as ::core::ffi::c_uint
            {
                ll_reject(
                    op,
                    BLE_ERR_INVALID_LL_PARAMS as ::core::ffi::c_int as uint8_t,
                );
                return 1 as ::core::ffi::c_int;
            }
            ble_ll_conn_update(
                ble_rd16(p.offset(1 as ::core::ffi::c_int as isize)),
                ble_rd16(p.offset(3 as ::core::ffi::c_int as isize)),
                ble_rd16(p.offset(7 as ::core::ffi::c_int as isize)),
            );
            return 1 as ::core::ffi::c_int;
        }
        16 => return 1 as ::core::ffi::c_int,
        4 => {
            if bll.lproc as ::core::ffi::c_int == P_ENC as ::core::ffi::c_int {
                llc_enc_rsp(p);
            }
            return 1 as ::core::ffi::c_int;
        }
        11 => {
            if bll.lproc as ::core::ffi::c_int == P_ENC as ::core::ffi::c_int
                && llc.pausing as ::core::ffi::c_int != 0
            {
                llc_pause_rsp();
            }
            return 1 as ::core::ffi::c_int;
        }
        5 => {
            if bll.lproc as ::core::ffi::c_int != P_ENC as ::core::ffi::c_int {
                return 1 as ::core::ffi::c_int;
            }
            bll.enc_tx = 1 as uint8_t;
            bll.enc_rx = bll.enc_tx;
            ll_ctrl(
                LL_START_ENC_RSP as ::core::ffi::c_int as uint8_t,
                &raw mut d as *mut uint8_t,
                0 as uint8_t,
            );
            return 1 as ::core::ffi::c_int;
        }
        6 => {
            if bll.lproc as ::core::ffi::c_int != P_ENC as ::core::ffi::c_int || bll.enc_rx == 0 {
                return 1 as ::core::ffi::c_int;
            }
            bll.lproc = P_NONE as ::core::ffi::c_int as uint8_t;
            bll.tx_paused = 0 as uint8_t;
            ble_host_encrypted();
            return 1 as ::core::ffi::c_int;
        }
        13 => {
            if bll.lproc as ::core::ffi::c_int != P_ENC as ::core::ffi::c_int {
                return 0 as ::core::ffi::c_int;
            }
            llc_enc_failed(*p.offset(1 as ::core::ffi::c_int as isize));
            return 1 as ::core::ffi::c_int;
        }
        17 => {
            if bll.lproc as ::core::ffi::c_int != P_ENC as ::core::ffi::c_int
                || *p.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
                    != LL_ENC_REQ as ::core::ffi::c_int
                    && *p.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
                        != LL_PAUSE_ENC_REQ as ::core::ffi::c_int
            {
                return 0 as ::core::ffi::c_int;
            }
            llc_enc_failed(*p.offset(2 as ::core::ffi::c_int as isize));
            return 1 as ::core::ffi::c_int;
        }
        7 => {
            if bll.lproc as ::core::ffi::c_int != P_ENC as ::core::ffi::c_int
                || *p.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
                    != LL_ENC_REQ as ::core::ffi::c_int
                    && *p.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
                        != LL_PAUSE_ENC_REQ as ::core::ffi::c_int
            {
                return 0 as ::core::ffi::c_int;
            }
            llc_enc_failed(BLE_ERR_UNSUPP_REMOTE as ::core::ffi::c_int as uint8_t);
            return 1 as ::core::ffi::c_int;
        }
        _ => return 0 as ::core::ffi::c_int,
    };
}
unsafe extern "C" fn ll_lengths(mut d: *const uint8_t) {
    let mut rx_o: uint32_t = ble_rd16(d) as uint32_t;
    let mut rx_t: uint32_t = ble_rd16(d.offset(2 as ::core::ffi::c_int as isize)) as uint32_t;
    let mut tx_o: uint32_t = ble_rd16(d.offset(4 as ::core::ffi::c_int as isize)) as uint32_t;
    let mut tx_t: uint32_t = ble_rd16(d.offset(6 as ::core::ffi::c_int as isize)) as uint32_t;
    let mut i: uint32_t = 0;
    i = 0 as uint32_t;
    while i < 4 as uint32_t {
        bll.peer_len[i as usize] = ble_rd16(d.offset((2 as uint32_t).wrapping_mul(i) as isize));
        i = i.wrapping_add(1);
    }
    let mut rx_by_t: uint32_t = if rx_t >= 328 as uint32_t {
        rx_t.wrapping_div(8 as uint32_t)
            .wrapping_sub(14 as uint32_t)
    } else {
        27 as uint32_t
    };
    let mut tx_by_t: uint32_t = if tx_t >= 328 as uint32_t {
        tx_t.wrapping_div(8 as uint32_t)
            .wrapping_sub(14 as uint32_t)
    } else {
        27 as uint32_t
    };
    rx_o = ble_min(
        ble_min(
            if rx_o < 27 as uint32_t {
                27 as uint32_t
            } else {
                rx_o
            },
            rx_by_t,
        ),
        251 as uint32_t,
    );
    tx_o = ble_min(
        ble_min(
            if tx_o < 27 as uint32_t {
                27 as uint32_t
            } else {
                tx_o
            },
            tx_by_t,
        ),
        251 as uint32_t,
    );
    bll.max_tx = rx_o as uint8_t;
    bll.max_rx = tx_o as uint8_t;
    bll.len_done = 1 as uint8_t;
    ble_hw_set_lengths(bll.max_tx, bll.max_rx);
}
unsafe extern "C" fn ll_our_lengths(mut d: *mut uint8_t) {
    ble_wr16(d, 251 as uint32_t);
    ble_wr16(
        d.offset(2 as ::core::ffi::c_int as isize),
        (251 as uint32_t)
            .wrapping_add(14 as uint32_t)
            .wrapping_mul(8 as uint32_t),
    );
    ble_wr16(d.offset(4 as ::core::ffi::c_int as isize), 251 as uint32_t);
    ble_wr16(
        d.offset(6 as ::core::ffi::c_int as isize),
        (251 as uint32_t)
            .wrapping_add(14 as uint32_t)
            .wrapping_mul(8 as uint32_t),
    );
}
unsafe extern "C" fn ll_features(mut op: uint8_t, mut peer: uint8_t) {
    let mut d: [uint8_t; 8] = [0; 8];
    ble_zero(&raw mut d as *mut uint8_t, 8 as uint32_t);
    bll.peer_feat = peer;
    bll.feat_known = 1 as uint8_t;
    d[0 as ::core::ffi::c_int as usize] =
        (((if 1 as ::core::ffi::c_int != 0 && fm1_ble_pairing_allowed() != 0 {
            (1 as ::core::ffi::c_uint) << 0 as ::core::ffi::c_int
                | (1 as ::core::ffi::c_uint) << 4 as ::core::ffi::c_int
        } else {
            0 as ::core::ffi::c_uint
        }) | (1 as ::core::ffi::c_uint) << 1 as ::core::ffi::c_int
            | (1 as ::core::ffi::c_uint) << 2 as ::core::ffi::c_int
            | (1 as ::core::ffi::c_uint) << 3 as ::core::ffi::c_int
            | (if 251 as ::core::ffi::c_uint > 27 as ::core::ffi::c_uint {
                (1 as ::core::ffi::c_uint) << 5 as ::core::ffi::c_int
            } else {
                0 as ::core::ffi::c_uint
            }))
            & peer as ::core::ffi::c_uint) as uint8_t;
    if op != 0 {
        ll_ctrl(op, &raw mut d as *mut uint8_t, 8 as uint8_t);
    }
}
unsafe extern "C" fn ll_version_send() -> ::core::ffi::c_int {
    let mut d: [uint8_t; 5] = [0; 5];
    if bll.ver_sent != 0 {
        return 0 as ::core::ffi::c_int;
    }
    d[0 as ::core::ffi::c_int as usize] = 9 as uint8_t;
    ble_wr16(
        (&raw mut d as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize),
        0xffff as uint32_t,
    );
    ble_wr16(
        (&raw mut d as *mut uint8_t).offset(3 as ::core::ffi::c_int as isize),
        0x1 as uint32_t,
    );
    bll.ver_sent = ll_ctrl(
        LL_VERSION_IND as ::core::ffi::c_int as uint8_t,
        &raw mut d as *mut uint8_t,
        5 as uint8_t,
    ) as uint8_t;
    return bll.ver_sent as ::core::ffi::c_int;
}
unsafe extern "C" fn ll_instant_ok(mut instant: uint16_t) -> ::core::ffi::c_int {
    return (((instant as ::core::ffi::c_int
        - (bll.last_evt as ::core::ffi::c_uint).wrapping_add(1 as ::core::ffi::c_uint) as uint16_t
            as ::core::ffi::c_int) as uint16_t as ::core::ffi::c_uint)
        < 32767 as ::core::ffi::c_uint) as ::core::ffi::c_int;
}
unsafe extern "C" fn ll_rx_ctrl(mut p: *const uint8_t, mut n: uint8_t) {
    static mut LEN: [uint8_t; 26] = [
        12 as ::core::ffi::c_int as uint8_t,
        8 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
        23 as ::core::ffi::c_int as uint8_t,
        13 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
        9 as ::core::ffi::c_int as uint8_t,
        9 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        6 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
        9 as ::core::ffi::c_int as uint8_t,
        24 as ::core::ffi::c_int as uint8_t,
        24 as ::core::ffi::c_int as uint8_t,
        3 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        9 as ::core::ffi::c_int as uint8_t,
        9 as ::core::ffi::c_int as uint8_t,
        3 as ::core::ffi::c_int as uint8_t,
        3 as ::core::ffi::c_int as uint8_t,
        5 as ::core::ffi::c_int as uint8_t,
        3 as ::core::ffi::c_int as uint8_t,
    ];
    let mut op: uint8_t = *p.offset(0 as ::core::ffi::c_int as isize);
    let mut d: [uint8_t; 24] = [0; 24];
    if n == 0 {
        return;
    }
    if op as usize >= ::core::mem::size_of::<[uint8_t; 26]>() as usize
        || n as ::core::ffi::c_int != LEN[op as usize] as ::core::ffi::c_int
    {
        ll_unknown(op);
        return;
    }
    if (op as ::core::ffi::c_int == LL_ENC_RSP as ::core::ffi::c_int
        || op as ::core::ffi::c_int == LL_START_ENC_REQ as ::core::ffi::c_int
        || op as ::core::ffi::c_int == LL_START_ENC_RSP as ::core::ffi::c_int
        || op as ::core::ffi::c_int == LL_PAUSE_ENC_RSP as ::core::ffi::c_int)
        && fm1_ble_pairing_allowed() == 0
    {
        ll_unknown(op);
        return;
    }
    if bll.central as ::core::ffi::c_int != 0 && llc_rx_ctrl(op, p, n) != 0 {
        return;
    }
    match op as ::core::ffi::c_int {
        0 => {
            let mut instant: uint16_t = ble_rd16(p.offset(10 as ::core::ffi::c_int as isize));
            if ll_instant_ok(instant) == 0 {
                ll_close(BLE_ERR_INSTANT_PASSED as ::core::ffi::c_int as uint8_t);
                return;
            }
            bll.upd.win_size = *p.offset(1 as ::core::ffi::c_int as isize);
            bll.upd.win_offset = ble_rd16(p.offset(2 as ::core::ffi::c_int as isize));
            bll.upd.interval = ble_rd16(p.offset(4 as ::core::ffi::c_int as isize));
            bll.upd.latency = 0 as uint16_t;
            bll.upd.timeout = ble_rd16(p.offset(8 as ::core::ffi::c_int as isize));
            bll.upd.instant = instant;
            if ll_params_ok(
                bll.upd.interval as uint32_t,
                ble_rd16(p.offset(6 as ::core::ffi::c_int as isize)) as uint32_t,
                bll.upd.timeout as uint32_t,
            ) == 0
            {
                ll_close(BLE_ERR_INVALID_LL_PARAMS as ::core::ffi::c_int as uint8_t);
                return;
            }
            bll.upd_pending = 1 as uint8_t;
            ble_hw_conn_update(&raw mut bll.upd);
            if bll.rproc as ::core::ffi::c_int == P_UPD as ::core::ffi::c_int {
                bll.rproc = P_NONE as ::core::ffi::c_int as uint8_t;
            }
            return;
        }
        1 => {
            let mut m: ble_chmap = ble_chmap {
                used: [0; 37],
                n: 0,
            };
            let mut instant_0: uint16_t = ble_rd16(p.offset(6 as ::core::ffi::c_int as isize));
            if ll_instant_ok(instant_0) == 0 {
                ll_close(BLE_ERR_INSTANT_PASSED as ::core::ffi::c_int as uint8_t);
                return;
            }
            ble_cpy(
                &raw mut bll.new_chm as *mut uint8_t,
                p.offset(1 as ::core::ffi::c_int as isize),
                5 as uint32_t,
            );
            bll.new_chm[4 as ::core::ffi::c_int as usize] =
                (bll.new_chm[4 as ::core::ffi::c_int as usize] as ::core::ffi::c_uint
                    & 0x1f as ::core::ffi::c_uint) as uint8_t;
            if ble_chmap_set(
                &raw mut m,
                &raw mut bll.new_chm as *mut uint8_t as *const uint8_t,
            ) == 0
            {
                ll_close(BLE_ERR_INVALID_LL_PARAMS as ::core::ffi::c_int as uint8_t);
                return;
            }
            bll.chm_instant = instant_0;
            bll.chm_pending = 1 as uint8_t;
            ble_hw_chmap_update(
                &raw mut bll.new_chm as *mut uint8_t as *const uint8_t,
                instant_0,
            );
            return;
        }
        2 => {
            bll.term_rx = 1 as uint8_t;
            bll.term_reason = *p.offset(1 as ::core::ffi::c_int as isize);
            return;
        }
        8 => {
            ll_features(
                LL_FEATURE_RSP as ::core::ffi::c_int as uint8_t,
                *p.offset(1 as ::core::ffi::c_int as isize),
            );
            return;
        }
        9 => {
            ll_features(0 as uint8_t, *p.offset(1 as ::core::ffi::c_int as isize));
            if bll.lproc as ::core::ffi::c_int == P_FEAT as ::core::ffi::c_int {
                bll.lproc = P_NONE as ::core::ffi::c_int as uint8_t;
            }
            return;
        }
        12 => {
            if bll.lproc as ::core::ffi::c_int == P_VER as ::core::ffi::c_int {
                bll.lproc = P_NONE as ::core::ffi::c_int as uint8_t;
            }
            ll_version_send();
            return;
        }
        18 => {
            ll_ctrl(
                LL_PING_RSP as ::core::ffi::c_int as uint8_t,
                &raw mut d as *mut uint8_t,
                0 as uint8_t,
            );
            return;
        }
        20 => {
            ll_lengths(p.offset(1 as ::core::ffi::c_int as isize));
            ll_our_lengths(&raw mut d as *mut uint8_t);
            ll_ctrl(
                LL_LENGTH_RSP as ::core::ffi::c_int as uint8_t,
                &raw mut d as *mut uint8_t,
                8 as uint8_t,
            );
            return;
        }
        21 => {
            ll_lengths(p.offset(1 as ::core::ffi::c_int as isize));
            if bll.lproc as ::core::ffi::c_int == P_LEN as ::core::ffi::c_int {
                bll.lproc = P_NONE as ::core::ffi::c_int as uint8_t;
            }
            return;
        }
        22 => {
            d[0 as ::core::ffi::c_int as usize] = 1 as uint8_t;
            d[1 as ::core::ffi::c_int as usize] = 1 as uint8_t;
            ll_ctrl(
                LL_PHY_RSP as ::core::ffi::c_int as uint8_t,
                &raw mut d as *mut uint8_t,
                2 as uint8_t,
            );
            bll.rproc = P_PHY as ::core::ffi::c_int as uint8_t;
            bll.rproc_t = ble_hw_time_us();
            return;
        }
        24 => {
            if bll.rproc as ::core::ffi::c_int == P_PHY as ::core::ffi::c_int {
                bll.rproc = P_NONE as ::core::ffi::c_int as uint8_t;
            }
            if (*p.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
                | *p.offset(2 as ::core::ffi::c_int as isize) as ::core::ffi::c_int)
                as ::core::ffi::c_uint
                & !(1 as ::core::ffi::c_uint)
                != 0
            {
                ll_close(BLE_ERR_UNSUPP_REMOTE as ::core::ffi::c_int as uint8_t);
            }
            return;
        }
        15 => {
            if ll_params_ok(
                ble_rd16(p.offset(3 as ::core::ffi::c_int as isize)) as uint32_t,
                ble_rd16(p.offset(5 as ::core::ffi::c_int as isize)) as uint32_t,
                ble_rd16(p.offset(7 as ::core::ffi::c_int as isize)) as uint32_t,
            ) == 0
                || ble_rd16(p.offset(1 as ::core::ffi::c_int as isize)) as ::core::ffi::c_int
                    > ble_rd16(p.offset(3 as ::core::ffi::c_int as isize)) as ::core::ffi::c_int
                || (ble_rd16(p.offset(1 as ::core::ffi::c_int as isize)) as ::core::ffi::c_uint)
                    < 6 as ::core::ffi::c_uint
            {
                ll_reject(
                    op,
                    BLE_ERR_INVALID_LL_PARAMS as ::core::ffi::c_int as uint8_t,
                );
                return;
            }
            if ble_host_audio() != 0
                && (ble_rd16(p.offset(3 as ::core::ffi::c_int as isize)) as ::core::ffi::c_uint)
                    < 24 as ::core::ffi::c_uint
            {
                ll_reject(op, BLE_ERR_UNACCEPT_PARAMS as ::core::ffi::c_int as uint8_t);
                return;
            }
            ll_ctrl(
                LL_CONNECTION_PARAM_RSP as ::core::ffi::c_int as uint8_t,
                p.offset(1 as ::core::ffi::c_int as isize),
                23 as uint8_t,
            );
            bll.rproc = P_UPD as ::core::ffi::c_int as uint8_t;
            bll.rproc_t = ble_hw_time_us();
            return;
        }
        7 | 13 | 17 => {
            if bll.lproc as ::core::ffi::c_int == P_FEAT as ::core::ffi::c_int
                || bll.lproc as ::core::ffi::c_int == P_LEN as ::core::ffi::c_int
            {
                bll.lproc = P_NONE as ::core::ffi::c_int as uint8_t;
            }
            if op as ::core::ffi::c_int == LL_UNKNOWN_RSP as ::core::ffi::c_int
                && *p.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
                    == LL_PERIPHERAL_FEATURE_REQ as ::core::ffi::c_int
            {
                bll.feat_known = 1 as uint8_t;
            }
            if op as ::core::ffi::c_int == LL_UNKNOWN_RSP as ::core::ffi::c_int
                && *p.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
                    == LL_LENGTH_REQ as ::core::ffi::c_int
            {
                bll.len_done = 1 as uint8_t;
            }
            return;
        }
        3 => {
            let mut ltk: [uint8_t; 16] = [0; 16];
            let mut skd: [uint8_t; 16] = [0; 16];
            let mut i: uint8_t = 0;
            if fm1_ble_pairing_allowed() == 0 {
                ll_reject(op, BLE_ERR_UNSUPP_REMOTE as ::core::ffi::c_int as uint8_t);
                return;
            }
            bll.tx_paused = 1 as uint8_t;
            ble_hw_rand(&raw mut d as *mut uint8_t, 12 as uint8_t);
            ll_ctrl(
                LL_ENC_RSP as ::core::ffi::c_int as uint8_t,
                &raw mut d as *mut uint8_t,
                12 as uint8_t,
            );
            if ble_host_ltk(
                p.offset(1 as ::core::ffi::c_int as isize),
                ble_rd16(p.offset(9 as ::core::ffi::c_int as isize)),
                &raw mut ltk as *mut uint8_t,
            ) == 0
            {
                bll.tx_paused = 0 as uint8_t;
                ll_reject(op, BLE_ERR_PIN_KEY_MISSING as ::core::ffi::c_int as uint8_t);
                return;
            }
            i = 0 as uint8_t;
            while (i as ::core::ffi::c_uint) < 8 as ::core::ffi::c_uint {
                skd[i as usize] = d[(7 as ::core::ffi::c_int - i as ::core::ffi::c_int) as usize];
                skd[(8 as ::core::ffi::c_int + i as ::core::ffi::c_int) as usize] = *p.offset(
                    (11 as ::core::ffi::c_int + 7 as ::core::ffi::c_int - i as ::core::ffi::c_int)
                        as isize,
                );
                i = i.wrapping_add(1);
            }
            i = 0 as uint8_t;
            while (i as ::core::ffi::c_uint) < 16 as ::core::ffi::c_uint {
                bll.ccm_rx.key[i as usize] =
                    ltk[(15 as ::core::ffi::c_int - i as ::core::ffi::c_int) as usize];
                i = i.wrapping_add(1);
            }
            ble_aes128(
                &raw mut bll.ccm_rx.key as *mut uint8_t as *const uint8_t,
                &raw mut skd as *mut uint8_t as *const uint8_t,
                &raw mut bll.ccm_rx.key as *mut uint8_t,
            );
            ble_cpy(
                &raw mut bll.ccm_rx.iv as *mut uint8_t,
                p.offset(19 as ::core::ffi::c_int as isize),
                4 as uint32_t,
            );
            ble_cpy(
                (&raw mut bll.ccm_rx.iv as *mut uint8_t).offset(4 as ::core::ffi::c_int as isize),
                (&raw mut d as *mut uint8_t).offset(8 as ::core::ffi::c_int as isize),
                4 as uint32_t,
            );
            bll.ccm_rx.ctr = 0 as uint32_t;
            bll.ccm_rx.ctr_hi = 0 as uint8_t;
            bll.ccm_tx = bll.ccm_rx;
            bll.ccm_rx.dir = 1 as uint8_t;
            bll.ccm_tx.dir = 0 as uint8_t;
            ll_ctrl(
                LL_START_ENC_REQ as ::core::ffi::c_int as uint8_t,
                &raw mut d as *mut uint8_t,
                0 as uint8_t,
            );
            bll.enc_rx = 1 as uint8_t;
            bll.rproc = P_ENC as ::core::ffi::c_int as uint8_t;
            bll.rproc_t = ble_hw_time_us();
            return;
        }
        6 => {
            if bll.rproc as ::core::ffi::c_int != P_ENC as ::core::ffi::c_int || bll.enc_rx == 0 {
                return;
            }
            bll.enc_tx = 1 as uint8_t;
            ll_ctrl(
                LL_START_ENC_RSP as ::core::ffi::c_int as uint8_t,
                &raw mut d as *mut uint8_t,
                0 as uint8_t,
            );
            bll.tx_paused = 0 as uint8_t;
            bll.rproc = P_NONE as ::core::ffi::c_int as uint8_t;
            ble_host_encrypted();
            return;
        }
        _ => {
            ll_unknown(op);
            return;
        }
    };
}
unsafe extern "C" fn ble_ll_hw_rx(mut pdu: *const uint8_t, mut len: uint16_t) {
    let mut n: uint8_t = 0;
    let mut llid: uint8_t = 0;
    let mut p: *const uint8_t = pdu.offset(2 as ::core::ffi::c_int as isize);
    if bll.state as ::core::ffi::c_int != LL_CONN as ::core::ffi::c_int
        || (len as ::core::ffi::c_uint) < 2 as ::core::ffi::c_uint
        || *pdu.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
            > (len as ::core::ffi::c_uint).wrapping_sub(2 as ::core::ffi::c_uint)
    {
        return;
    }
    n = *pdu.offset(1 as ::core::ffi::c_int as isize);
    llid = (*pdu.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
        & 3 as ::core::ffi::c_uint) as uint8_t;
    bll.established = 1 as uint8_t;
    if bll.enc_rx as ::core::ffi::c_int != 0 && n as ::core::ffi::c_int != 0 {
        if n as ::core::ffi::c_uint
            > (4 as ::core::ffi::c_uint).wrapping_add(251 as ::core::ffi::c_uint)
        {
            return;
        }
        ble_cpy(&raw mut bll.rxbuf as *mut uint8_t, p, n as uint32_t);
        if ble_ccm_decrypt(
            &raw mut bll.ccm_rx,
            *pdu.offset(0 as ::core::ffi::c_int as isize),
            &raw mut bll.rxbuf as *mut uint8_t,
            n,
        ) == 0
        {
            ll_close(BLE_ERR_MIC_FAILURE as ::core::ffi::c_int as uint8_t);
            return;
        }
        p = &raw mut bll.rxbuf as *mut uint8_t;
        n = (n as ::core::ffi::c_uint).wrapping_sub(4 as ::core::ffi::c_uint) as uint8_t;
    }
    if n as ::core::ffi::c_uint > 251 as ::core::ffi::c_uint {
        return;
    }
    if llid as ::core::ffi::c_uint == 3 as ::core::ffi::c_uint {
        ll_rx_ctrl(p, n);
    } else if llid as ::core::ffi::c_int != 0
        && n as ::core::ffi::c_int != 0
        && bll.lproc as ::core::ffi::c_int != P_TERM as ::core::ffi::c_int
    {
        ble_host_rx(
            p,
            n,
            (llid as ::core::ffi::c_uint == 2 as ::core::ffi::c_uint) as ::core::ffi::c_int
                as uint8_t,
        );
    }
}
unsafe extern "C" fn ll_start_procs(mut now: uint32_t) {
    let mut d: [uint8_t; 8] = [0; 8];
    if bll.lproc as ::core::ffi::c_int != P_NONE as ::core::ffi::c_int || bll.established == 0 {
        return;
    }
    if bll.central != 0 {
        llc_start_procs(now);
        return;
    }
    if 251 as ::core::ffi::c_uint > 27 as ::core::ffi::c_uint
        && bll.len_done == 0
        && (bll.feat_known == 0
            || bll.peer_feat as ::core::ffi::c_uint
                & (1 as ::core::ffi::c_uint) << 5 as ::core::ffi::c_int
                != 0)
        && (bll.last_evt as ::core::ffi::c_uint).wrapping_add(1 as ::core::ffi::c_uint) as uint16_t
            as ::core::ffi::c_uint
            >= 6 as ::core::ffi::c_uint
    {
        ll_our_lengths(&raw mut d as *mut uint8_t);
        if ll_ctrl(
            LL_LENGTH_REQ as ::core::ffi::c_int as uint8_t,
            &raw mut d as *mut uint8_t,
            8 as uint8_t,
        ) != 0
        {
            bll.lproc = P_LEN as ::core::ffi::c_int as uint8_t;
            bll.lproc_t = now;
        }
    } else if bll.feat_known == 0
        && 1 as ::core::ffi::c_int != 0
        && (bll.last_evt as ::core::ffi::c_uint).wrapping_add(1 as ::core::ffi::c_uint) as uint16_t
            as ::core::ffi::c_uint
            >= 6 as ::core::ffi::c_uint
    {
        ble_zero(&raw mut d as *mut uint8_t, 8 as uint32_t);
        d[0 as ::core::ffi::c_int as usize] =
            ((if 1 as ::core::ffi::c_int != 0 && fm1_ble_pairing_allowed() != 0 {
                (1 as ::core::ffi::c_uint) << 0 as ::core::ffi::c_int
                    | (1 as ::core::ffi::c_uint) << 4 as ::core::ffi::c_int
            } else {
                0 as ::core::ffi::c_uint
            }) | (1 as ::core::ffi::c_uint) << 1 as ::core::ffi::c_int
                | (1 as ::core::ffi::c_uint) << 2 as ::core::ffi::c_int
                | (1 as ::core::ffi::c_uint) << 3 as ::core::ffi::c_int
                | (if 251 as ::core::ffi::c_uint > 27 as ::core::ffi::c_uint {
                    (1 as ::core::ffi::c_uint) << 5 as ::core::ffi::c_int
                } else {
                    0 as ::core::ffi::c_uint
                })) as uint8_t;
        if ll_ctrl(
            LL_PERIPHERAL_FEATURE_REQ as ::core::ffi::c_int as uint8_t,
            &raw mut d as *mut uint8_t,
            8 as uint8_t,
        ) != 0
        {
            bll.lproc = P_FEAT as ::core::ffi::c_int as uint8_t;
            bll.lproc_t = now;
        }
    } else if 251 as ::core::ffi::c_uint > 27 as ::core::ffi::c_uint
        && bll.feat_known as ::core::ffi::c_int != 0
        && bll.len_done == 0
        && bll.peer_feat as ::core::ffi::c_uint
            & (1 as ::core::ffi::c_uint) << 5 as ::core::ffi::c_int
            != 0
    {
        ll_our_lengths(&raw mut d as *mut uint8_t);
        if ll_ctrl(
            LL_LENGTH_REQ as ::core::ffi::c_int as uint8_t,
            &raw mut d as *mut uint8_t,
            8 as uint8_t,
        ) != 0
        {
            bll.lproc = P_LEN as ::core::ffi::c_int as uint8_t;
            bll.lproc_t = now;
        }
    }
}
unsafe extern "C" fn ble_ll_hw_event_end(mut counter: uint16_t, mut rx_ok: uint8_t) {
    let mut now: uint32_t = ble_hw_time_us();
    if bll.state as ::core::ffi::c_int != LL_CONN as ::core::ffi::c_int {
        return;
    }
    bll.last_evt = counter;
    if rx_ok != 0 {
        bll.t_rx = now;
        bll.established = 1 as uint8_t;
    }
    if bll.term_rx != 0 {
        ll_close_by(bll.term_reason, BDC_PEER as ::core::ffi::c_int as uint8_t);
        return;
    }
    if bll.upd_pending as ::core::ffi::c_int != 0
        && ((counter as ::core::ffi::c_int - bll.upd.instant as ::core::ffi::c_int) as uint16_t
            as ::core::ffi::c_uint)
            < 0x8000 as ::core::ffi::c_uint
    {
        bll.upd_pending = 0 as uint8_t;
        bll.interval = bll.upd.interval;
        bll.timeout = bll.upd.timeout;
        bll.t_rx = now;
        if bll.lproc as ::core::ffi::c_int == P_UPD as ::core::ffi::c_int {
            bll.lproc = P_NONE as ::core::ffi::c_int as uint8_t;
        }
    }
    if bll.chm_pending as ::core::ffi::c_int != 0
        && ((counter as ::core::ffi::c_int - bll.chm_instant as ::core::ffi::c_int) as uint16_t
            as ::core::ffi::c_uint)
            < 0x8000 as ::core::ffi::c_uint
    {
        bll.chm_pending = 0 as uint8_t;
        ble_cpy(
            &raw mut bll.chm as *mut uint8_t,
            &raw mut bll.new_chm as *mut uint8_t,
            5 as uint32_t,
        );
        if bll.lproc as ::core::ffi::c_int == P_UPD as ::core::ffi::c_int {
            bll.lproc = P_NONE as ::core::ffi::c_int as uint8_t;
        }
    }
    if bll.established == 0 {
        if now.wrapping_sub(bll.t_start)
            > (1 as uint32_t)
                .wrapping_add(bll.win_offset as uint32_t)
                .wrapping_add(bll.win_size as uint32_t)
                .wrapping_add((6 as uint32_t).wrapping_mul(bll.interval as uint32_t))
                .wrapping_mul(1250 as uint32_t)
        {
            ll_close_by(
                BLE_ERR_CONN_FAILED as ::core::ffi::c_int as uint8_t,
                BDC_ESTABLISH as ::core::ffi::c_int as uint8_t,
            );
            return;
        }
    } else if now.wrapping_sub(bll.t_rx) > (bll.timeout as uint32_t).wrapping_mul(10000 as uint32_t)
    {
        ll_close_by(
            BLE_ERR_CONN_TIMEOUT as ::core::ffi::c_int as uint8_t,
            BDC_SUPERVISION as ::core::ffi::c_int as uint8_t,
        );
        return;
    }
    if bll.lproc as ::core::ffi::c_int == P_TERM as ::core::ffi::c_int
        && now.wrapping_sub(bll.lproc_t) > (bll.timeout as uint32_t).wrapping_mul(10000 as uint32_t)
    {
        ll_close_by(
            BLE_ERR_LOCAL_HOST as ::core::ffi::c_int as uint8_t,
            BDC_TERM_UNACKED as ::core::ffi::c_int as uint8_t,
        );
        return;
    }
    if bll.lproc as ::core::ffi::c_int != P_NONE as ::core::ffi::c_int
        && bll.lproc as ::core::ffi::c_int != P_TERM as ::core::ffi::c_int
        && now.wrapping_sub(bll.lproc_t) > 40000000 as uint32_t
        || bll.rproc as ::core::ffi::c_int != P_NONE as ::core::ffi::c_int
            && now.wrapping_sub(bll.rproc_t) > 40000000 as uint32_t
    {
        ll_close_by(
            BLE_ERR_LL_RSP_TIMEOUT as ::core::ffi::c_int as uint8_t,
            BDC_PROC_TIMEOUT as ::core::ffi::c_int as uint8_t,
        );
        return;
    }
    ll_start_procs(now);
    if bll.lproc as ::core::ffi::c_int != P_TERM as ::core::ffi::c_int {
        ble_host_event();
    }
}
static mut BLE_UUID_MIDI_SVC: [uint8_t; 16] = [
    0 as ::core::ffi::c_int as uint8_t,
    0xc7 as ::core::ffi::c_int as uint8_t,
    0xc4 as ::core::ffi::c_int as uint8_t,
    0x4e as ::core::ffi::c_int as uint8_t,
    0xe3 as ::core::ffi::c_int as uint8_t,
    0x6c as ::core::ffi::c_int as uint8_t,
    0x51 as ::core::ffi::c_int as uint8_t,
    0xa7 as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0x4b as ::core::ffi::c_int as uint8_t,
    0xe8 as ::core::ffi::c_int as uint8_t,
    0xed as ::core::ffi::c_int as uint8_t,
    0x5a as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
];
unsafe extern "C" fn smp_send(mut p: *const uint8_t, mut n: uint16_t) {
    ble_ll_send(L2CAP_CID_SMP as ::core::ffi::c_int as uint16_t, p, n);
}
unsafe extern "C" fn smp_fail(mut why: uint8_t) {
    let mut f: [uint8_t; 2] = [0; 2];
    f[0 as ::core::ffi::c_int as usize] = SMP_FAILED as ::core::ffi::c_int as uint8_t;
    f[1 as ::core::ffi::c_int as usize] = why;
    smp_send(&raw mut f as *mut uint8_t, 2 as uint16_t);
}
static mut bsmp: C2RustUnnamed_12 = C2RustUnnamed_12 {
    st: 0,
    key_size: 0,
    bond: 0,
    ours: 0,
    theirs: 0,
    preq: [0; 7],
    pres: [0; 7],
    mconf: [0; 16],
    srand: [0; 16],
    stk: [0; 16],
    irk: [0; 16],
    has_irk: 0,
    init: 0,
    mrand: [0; 16],
    tk: [0; 16],
    mitm: 0,
    auth: 0,
    t0: 0,
    keys: ble_keys {
        has: 0,
        ltk: [0; 16],
        rand: [0; 8],
        ediv: 0,
        irk: [0; 16],
        id: [0; 6],
        id_rand: 0,
    },
};
static mut smp_passkey: uint32_t = 0xffffffff as uint32_t;
unsafe extern "C" fn ble_smp_reset() {
    ble_zero(
        &raw mut bsmp as *mut uint8_t,
        ::core::mem::size_of::<C2RustUnnamed_12>() as uint32_t,
    );
    smp_passkey = 0xffffffff as ::core::ffi::c_uint as uint32_t;
}
unsafe extern "C" fn ble_smp_connected() {
    ble_smp_reset();
    if ble_ll_central() != 0 {
        return;
    }
}
unsafe extern "C" fn smp_cut(mut k: *mut uint8_t) {
    ble_zero(
        k.offset(bsmp.key_size as ::core::ffi::c_int as isize),
        (16 as uint32_t).wrapping_sub(bsmp.key_size as uint32_t),
    );
}
unsafe extern "C" fn smp_c1(mut r: *const uint8_t, mut out: *mut uint8_t) {
    static mut tk: [uint8_t; 16] = [
        0 as ::core::ffi::c_int as uint8_t,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
    ];
    let mut own: [uint8_t; 6] = [0; 6];
    let mut peer: [uint8_t; 6] = [0; 6];
    let mut t: uint8_t = ble_ll_addrs(&raw mut own as *mut uint8_t, &raw mut peer as *mut uint8_t);
    if bsmp.init != 0 {
        ble_smp_c1(
            &raw mut bsmp.tk as *mut uint8_t as *const uint8_t,
            r,
            &raw mut bsmp.preq as *mut uint8_t as *const uint8_t,
            &raw mut bsmp.pres as *mut uint8_t as *const uint8_t,
            (t as ::core::ffi::c_uint & 1 as ::core::ffi::c_uint) as uint8_t,
            &raw mut own as *mut uint8_t as *const uint8_t,
            ((t as ::core::ffi::c_int >> 1 as ::core::ffi::c_int) as ::core::ffi::c_uint
                & 1 as ::core::ffi::c_uint) as uint8_t,
            &raw mut peer as *mut uint8_t as *const uint8_t,
            out,
        );
        return;
    }
    ble_smp_c1(
        &raw const tk as *const uint8_t,
        r,
        &raw mut bsmp.preq as *mut uint8_t as *const uint8_t,
        &raw mut bsmp.pres as *mut uint8_t as *const uint8_t,
        ((t as ::core::ffi::c_int >> 1 as ::core::ffi::c_int) as ::core::ffi::c_uint
            & 1 as ::core::ffi::c_uint) as uint8_t,
        &raw mut peer as *mut uint8_t as *const uint8_t,
        (t as ::core::ffi::c_uint & 1 as ::core::ffi::c_uint) as uint8_t,
        &raw mut own as *mut uint8_t as *const uint8_t,
        out,
    );
}
unsafe extern "C" fn smp_own_irk(mut irk: *mut uint8_t) {
    static mut K: [uint8_t; 16] = [
        'O' as i32 as uint8_t,
        'p' as i32 as uint8_t,
        't' as i32 as uint8_t,
        'i' as i32 as uint8_t,
        'm' as i32 as uint8_t,
        'i' as i32 as uint8_t,
        's' as i32 as uint8_t,
        't' as i32 as uint8_t,
        ' ' as i32 as uint8_t,
        'I' as i32 as uint8_t,
        'R' as i32 as uint8_t,
        'K' as i32 as uint8_t,
        ' ' as i32 as uint8_t,
        'v' as i32 as uint8_t,
        '1' as i32 as uint8_t,
        0 as ::core::ffi::c_int as uint8_t,
    ];
    let mut own: [uint8_t; 6] = [0; 6];
    let mut peer: [uint8_t; 6] = [0; 6];
    let mut in_0: [uint8_t; 16] = [0; 16];
    ble_ll_addrs(&raw mut own as *mut uint8_t, &raw mut peer as *mut uint8_t);
    ble_zero(&raw mut in_0 as *mut uint8_t, 16 as uint32_t);
    ble_cpy(
        &raw mut in_0 as *mut uint8_t,
        &raw mut own as *mut uint8_t,
        6 as uint32_t,
    );
    ble_aes128(
        &raw const K as *const uint8_t,
        &raw mut in_0 as *mut uint8_t as *const uint8_t,
        irk,
    );
}
unsafe extern "C" fn smp_init_busy() -> ::core::ffi::c_int {
    return (bsmp.init as ::core::ffi::c_int != 0
        && bsmp.st as ::core::ffi::c_int >= I_RSP as ::core::ffi::c_int)
        as ::core::ffi::c_int;
}
unsafe extern "C" fn smp_init_send(mut p: *const uint8_t, mut n: uint16_t) {
    smp_send(p, n);
    bsmp.t0 = ble_hw_time_us();
}
unsafe extern "C" fn smp_init_fail(mut why: uint8_t, mut send: ::core::ffi::c_int) {
    if send != 0 {
        smp_fail(why);
    }
    bsmp.st = S_IDLE as ::core::ffi::c_int as uint8_t;
    smp_passkey = 0xffffffff as ::core::ffi::c_uint as uint32_t;
    send != 0;
    ble_central_paired(0 as ::core::ffi::c_int, why, bsmp.auth);
}
unsafe extern "C" fn ble_smp_pair(mut mitm: ::core::ffi::c_int) {
    let mut r: *mut uint8_t = &raw mut bsmp.preq as *mut uint8_t;
    if smp_init_busy() != 0 {
        return;
    }
    ble_smp_reset();
    bsmp.init = 1 as uint8_t;
    bsmp.mitm = (mitm != 0 as ::core::ffi::c_int) as ::core::ffi::c_int as uint8_t;
    *r.offset(0 as ::core::ffi::c_int as isize) = SMP_PAIR_REQ as ::core::ffi::c_int as uint8_t;
    *r.offset(1 as ::core::ffi::c_int as isize) = IO_DISPLAY_ONLY as ::core::ffi::c_int as uint8_t;
    *r.offset(2 as ::core::ffi::c_int as isize) = 0 as uint8_t;
    *r.offset(3 as ::core::ffi::c_int as isize) =
        (0x1 as ::core::ffi::c_uint | 0x4 as ::core::ffi::c_uint) as uint8_t;
    *r.offset(4 as ::core::ffi::c_int as isize) = 16 as uint8_t;
    *r.offset(5 as ::core::ffi::c_int as isize) =
        (0x1 as ::core::ffi::c_uint | 0x2 as ::core::ffi::c_uint) as uint8_t;
    *r.offset(6 as ::core::ffi::c_int as isize) =
        (0x1 as ::core::ffi::c_uint | 0x2 as ::core::ffi::c_uint) as uint8_t;
    smp_init_send(r, 7 as uint16_t);
    bsmp.st = I_RSP as ::core::ffi::c_int as uint8_t;
    mitm != 0;
}
unsafe extern "C" fn smp_init_passkey_method(mut rsp: *const uint8_t) -> ::core::ffi::c_int {
    return (*rsp.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
        == IO_KEYBOARD_ONLY as ::core::ffi::c_int
        || *rsp.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
            == IO_KEYBOARD_DISPLAY as ::core::ffi::c_int) as ::core::ffi::c_int;
}
unsafe extern "C" fn smp_init_rsp(mut p: *const uint8_t) {
    let mut c: [uint8_t; 17] = [0; 17];
    let mut k: [uint8_t; 4] = [0; 4];
    let mut pk: ::core::ffi::c_int = smp_init_passkey_method(p);
    if (*p.offset(4 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint)
        < 7 as ::core::ffi::c_uint
        || *p.offset(4 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
            > 16 as ::core::ffi::c_uint
    {
        smp_init_fail(
            SMP_E_KEY_SIZE as ::core::ffi::c_int as uint8_t,
            1 as ::core::ffi::c_int,
        );
        return;
    }
    if bsmp.mitm as ::core::ffi::c_int != 0 && pk == 0 {
        smp_init_fail(
            SMP_E_AUTH_REQ as ::core::ffi::c_int as uint8_t,
            1 as ::core::ffi::c_int,
        );
        return;
    }
    ble_cpy(&raw mut bsmp.pres as *mut uint8_t, p, 7 as uint32_t);
    bsmp.key_size = *p.offset(4 as ::core::ffi::c_int as isize);
    bsmp.bond = (*p.offset(3 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
        & 3 as ::core::ffi::c_uint
        == 0x1 as ::core::ffi::c_uint) as ::core::ffi::c_int as uint8_t;
    bsmp.ours = (*p.offset(5 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
        & bsmp.preq[5 as ::core::ffi::c_int as usize] as ::core::ffi::c_int)
        as uint8_t;
    bsmp.theirs = (*p.offset(6 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
        & bsmp.preq[6 as ::core::ffi::c_int as usize] as ::core::ffi::c_int)
        as uint8_t;
    if pk != 0 {
        ble_hw_rand(&raw mut k as *mut uint8_t, 4 as uint8_t);
        smp_passkey = (k[0 as ::core::ffi::c_int as usize] as uint32_t
            | (k[1 as ::core::ffi::c_int as usize] as uint32_t) << 8 as ::core::ffi::c_int
            | (k[2 as ::core::ffi::c_int as usize] as uint32_t) << 16 as ::core::ffi::c_int
            | (k[3 as ::core::ffi::c_int as usize] as uint32_t) << 24 as ::core::ffi::c_int)
            .wrapping_rem(1000000 as uint32_t);
        ble_smp_passkey_tk(smp_passkey, &raw mut bsmp.tk as *mut uint8_t);
        bsmp.auth = 1 as uint8_t;
    }
    ble_hw_rand(&raw mut bsmp.mrand as *mut uint8_t, 16 as uint8_t);
    c[0 as ::core::ffi::c_int as usize] = SMP_CONFIRM as ::core::ffi::c_int as uint8_t;
    smp_c1(
        &raw mut bsmp.mrand as *mut uint8_t as *const uint8_t,
        (&raw mut c as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize),
    );
    smp_init_send(&raw mut c as *mut uint8_t, 17 as uint16_t);
    bsmp.st = I_CONFIRM as ::core::ffi::c_int as uint8_t;
}
unsafe extern "C" fn smp_init_confirm(mut p: *const uint8_t) {
    let mut c: [uint8_t; 17] = [0; 17];
    ble_cpy(
        &raw mut bsmp.mconf as *mut uint8_t,
        p.offset(1 as ::core::ffi::c_int as isize),
        16 as uint32_t,
    );
    c[0 as ::core::ffi::c_int as usize] = SMP_RANDOM as ::core::ffi::c_int as uint8_t;
    ble_cpy(
        (&raw mut c as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize),
        &raw mut bsmp.mrand as *mut uint8_t,
        16 as uint32_t,
    );
    smp_init_send(&raw mut c as *mut uint8_t, 17 as uint16_t);
    bsmp.st = I_RANDOM as ::core::ffi::c_int as uint8_t;
}
unsafe extern "C" fn smp_init_random(mut p: *const uint8_t) {
    static mut zero: [uint8_t; 8] = [0 as ::core::ffi::c_int as uint8_t, 0, 0, 0, 0, 0, 0, 0];
    let mut c: [uint8_t; 16] = [0; 16];
    smp_c1(
        p.offset(1 as ::core::ffi::c_int as isize),
        &raw mut c as *mut uint8_t,
    );
    if ble_eq(
        &raw mut c as *mut uint8_t,
        &raw mut bsmp.mconf as *mut uint8_t,
        16 as uint32_t,
    ) == 0
    {
        smp_init_fail(
            SMP_E_CONFIRM as ::core::ffi::c_int as uint8_t,
            1 as ::core::ffi::c_int,
        );
        return;
    }
    smp_passkey = 0xffffffff as ::core::ffi::c_uint as uint32_t;
    ble_smp_s1(
        &raw mut bsmp.tk as *mut uint8_t as *const uint8_t,
        p.offset(1 as ::core::ffi::c_int as isize),
        &raw mut bsmp.mrand as *mut uint8_t as *const uint8_t,
        &raw mut bsmp.stk as *mut uint8_t,
    );
    smp_cut(&raw mut bsmp.stk as *mut uint8_t);
    bsmp.st = I_ENC as ::core::ffi::c_int as uint8_t;
    ble_ll_start_enc(
        &raw mut bsmp.stk as *mut uint8_t as *const uint8_t,
        &raw const zero as *const uint8_t,
        0 as uint16_t,
    );
}
unsafe extern "C" fn smp_init_our_keys() {
    let mut e: [uint8_t; 17] = [0; 17];
    let mut m: [uint8_t; 11] = [0; 11];
    if bsmp.ours as ::core::ffi::c_uint & 0x1 as ::core::ffi::c_uint != 0 {
        e[0 as ::core::ffi::c_int as usize] = SMP_ENC_INFO as ::core::ffi::c_int as uint8_t;
        ble_hw_rand(
            (&raw mut e as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize),
            16 as uint8_t,
        );
        smp_cut((&raw mut e as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize));
        m[0 as ::core::ffi::c_int as usize] = SMP_MASTER_ID as ::core::ffi::c_int as uint8_t;
        ble_hw_rand(
            (&raw mut m as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize),
            10 as uint8_t,
        );
        smp_send(&raw mut e as *mut uint8_t, 17 as uint16_t);
        smp_send(&raw mut m as *mut uint8_t, 11 as uint16_t);
    }
    if bsmp.ours as ::core::ffi::c_uint & 0x2 as ::core::ffi::c_uint != 0 {
        let mut own: [uint8_t; 6] = [0; 6];
        let mut peer: [uint8_t; 6] = [0; 6];
        let mut t: uint8_t =
            ble_ll_addrs(&raw mut own as *mut uint8_t, &raw mut peer as *mut uint8_t);
        e[0 as ::core::ffi::c_int as usize] = SMP_ID_INFO as ::core::ffi::c_int as uint8_t;
        smp_own_irk((&raw mut e as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize));
        m[0 as ::core::ffi::c_int as usize] = SMP_ID_ADDR as ::core::ffi::c_int as uint8_t;
        m[1 as ::core::ffi::c_int as usize] =
            (t as ::core::ffi::c_uint & 1 as ::core::ffi::c_uint) as uint8_t;
        ble_cpy(
            (&raw mut m as *mut uint8_t).offset(2 as ::core::ffi::c_int as isize),
            &raw mut own as *mut uint8_t,
            6 as uint32_t,
        );
        smp_send(&raw mut e as *mut uint8_t, 17 as uint16_t);
        smp_send(&raw mut m as *mut uint8_t, 8 as uint16_t);
    }
    bsmp.ours = 0 as uint8_t;
    bsmp.st = S_IDLE as ::core::ffi::c_int as uint8_t;
    bsmp.auth != 0;
    if bsmp.bond as ::core::ffi::c_int != 0 && bsmp.keys.has as ::core::ffi::c_int != 0 {
        if bsmp.auth != 0 {
            bsmp.keys.has =
                (bsmp.keys.has as ::core::ffi::c_uint | 4 as ::core::ffi::c_uint) as uint8_t;
        }
        ble_app_central_keys(&raw mut bsmp.keys);
    }
    ble_central_paired(1 as ::core::ffi::c_int, 0 as uint8_t, bsmp.auth);
}
unsafe extern "C" fn smp_init_keys_if_done() {
    if bsmp.st as ::core::ffi::c_int == I_KEYS as ::core::ffi::c_int
        && bsmp.theirs as ::core::ffi::c_uint
            & (0x1 as ::core::ffi::c_uint | 0x2 as ::core::ffi::c_uint | 0x4 as ::core::ffi::c_uint)
            == 0
    {
        smp_init_our_keys();
    }
}
unsafe extern "C" fn smp_init_encrypted() {
    if bsmp.init as ::core::ffi::c_int != 0
        && bsmp.st as ::core::ffi::c_int == I_ENC as ::core::ffi::c_int
    {
        bsmp.st = I_KEYS as ::core::ffi::c_int as uint8_t;
        smp_init_keys_if_done();
        return;
    }
    ble_central_encrypted();
}
unsafe extern "C" fn smp_init_their_key(mut p: *const uint8_t) {
    let mut op: uint8_t = *p.offset(0 as ::core::ffi::c_int as isize);
    match op as ::core::ffi::c_int {
        6 => {
            ble_cpy(
                &raw mut bsmp.keys.ltk as *mut uint8_t,
                p.offset(1 as ::core::ffi::c_int as isize),
                16 as uint32_t,
            );
            return;
        }
        7 => {
            bsmp.keys.ediv = ble_rd16(p.offset(1 as ::core::ffi::c_int as isize));
            ble_cpy(
                &raw mut bsmp.keys.rand as *mut uint8_t,
                p.offset(3 as ::core::ffi::c_int as isize),
                8 as uint32_t,
            );
            bsmp.keys.has =
                (bsmp.keys.has as ::core::ffi::c_uint | 1 as ::core::ffi::c_uint) as uint8_t;
            bsmp.theirs = (bsmp.theirs as ::core::ffi::c_int
                & !(0x1 as ::core::ffi::c_uint) as uint8_t as ::core::ffi::c_int)
                as uint8_t;
        }
        8 => {
            ble_cpy(
                &raw mut bsmp.keys.irk as *mut uint8_t,
                p.offset(1 as ::core::ffi::c_int as isize),
                16 as uint32_t,
            );
            return;
        }
        9 => {
            ble_cpy(
                &raw mut bsmp.keys.id as *mut uint8_t,
                p.offset(2 as ::core::ffi::c_int as isize),
                6 as uint32_t,
            );
            bsmp.keys.id_rand = (*p.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
                & 1 as ::core::ffi::c_uint) as uint8_t;
            bsmp.keys.has =
                (bsmp.keys.has as ::core::ffi::c_uint | 2 as ::core::ffi::c_uint) as uint8_t;
            bsmp.theirs = (bsmp.theirs as ::core::ffi::c_int
                & !(0x2 as ::core::ffi::c_uint) as uint8_t as ::core::ffi::c_int)
                as uint8_t;
        }
        _ => {
            bsmp.theirs = (bsmp.theirs as ::core::ffi::c_int
                & !(0x4 as ::core::ffi::c_uint) as uint8_t as ::core::ffi::c_int)
                as uint8_t;
        }
    }
    smp_init_keys_if_done();
}
unsafe extern "C" fn smp_init_rx(mut p: *const uint8_t, mut n: uint16_t) {
    static mut LEN: [uint8_t; 12] = [
        0 as ::core::ffi::c_int as uint8_t,
        0 as ::core::ffi::c_int as uint8_t,
        7 as ::core::ffi::c_int as uint8_t,
        17 as ::core::ffi::c_int as uint8_t,
        17 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
        17 as ::core::ffi::c_int as uint8_t,
        11 as ::core::ffi::c_int as uint8_t,
        17 as ::core::ffi::c_int as uint8_t,
        8 as ::core::ffi::c_int as uint8_t,
        17 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
    ];
    let mut op: uint8_t = *p.offset(0 as ::core::ffi::c_int as isize);
    let mut want: uint8_t = 0;
    if op as usize >= ::core::mem::size_of::<[uint8_t; 12]>() as usize || LEN[op as usize] == 0 {
        smp_fail(SMP_E_CMD as ::core::ffi::c_int as uint8_t);
        return;
    }
    if n as ::core::ffi::c_int != LEN[op as usize] as ::core::ffi::c_int {
        if smp_init_busy() != 0 {
            smp_init_fail(
                SMP_E_INVALID as ::core::ffi::c_int as uint8_t,
                1 as ::core::ffi::c_int,
            );
        }
        return;
    }
    match op as ::core::ffi::c_int {
        11 => {
            if smp_init_busy() == 0 {
                ble_central_sec_req(*p.offset(1 as ::core::ffi::c_int as isize));
            }
            return;
        }
        5 => {
            if !(ble_central_late_fail(
                *p.offset(1 as ::core::ffi::c_int as isize),
                if smp_init_busy() == 0 {
                    0 as ::core::ffi::c_int
                } else if bsmp.st as ::core::ffi::c_int == I_RSP as ::core::ffi::c_int {
                    1 as ::core::ffi::c_int
                } else {
                    2 as ::core::ffi::c_int
                },
            ) != 0)
            {
                if smp_init_busy() != 0 {
                    smp_init_fail(
                        *p.offset(1 as ::core::ffi::c_int as isize),
                        0 as ::core::ffi::c_int,
                    );
                }
            }
            return;
        }
        2 | 3 | 4 => {
            want = (if op as ::core::ffi::c_int == SMP_PAIR_RSP as ::core::ffi::c_int {
                I_RSP as ::core::ffi::c_int
            } else if op as ::core::ffi::c_int == SMP_CONFIRM as ::core::ffi::c_int {
                I_CONFIRM as ::core::ffi::c_int
            } else {
                I_RANDOM as ::core::ffi::c_int
            }) as uint8_t;
            if bsmp.init == 0 || bsmp.st as ::core::ffi::c_int != want as ::core::ffi::c_int {
                if smp_init_busy() != 0 {
                    smp_init_fail(
                        SMP_E_UNSPEC as ::core::ffi::c_int as uint8_t,
                        1 as ::core::ffi::c_int,
                    );
                }
                return;
            }
            if op as ::core::ffi::c_int == SMP_PAIR_RSP as ::core::ffi::c_int {
                smp_init_rsp(p);
            } else if op as ::core::ffi::c_int == SMP_CONFIRM as ::core::ffi::c_int {
                smp_init_confirm(p);
            } else {
                smp_init_random(p);
            }
            return;
        }
        _ => {
            if bsmp.init as ::core::ffi::c_int != 0
                && bsmp.st as ::core::ffi::c_int == I_KEYS as ::core::ffi::c_int
                && ble_ll_encrypted() != 0
            {
                smp_init_their_key(p);
            }
            return;
        }
    };
}
unsafe extern "C" fn smp_init_rsp_late(mut now: uint32_t) -> ::core::ffi::c_int {
    if bsmp.init == 0
        || bsmp.st as ::core::ffi::c_int != I_RSP as ::core::ffi::c_int
        || now.wrapping_sub(bsmp.t0) <= 5000000 as uint32_t
    {
        return 0 as ::core::ffi::c_int;
    }
    bsmp.st = S_IDLE as ::core::ffi::c_int as uint8_t;
    return 1 as ::core::ffi::c_int;
}
unsafe extern "C" fn smp_init_timed_out(mut now: uint32_t) -> ::core::ffi::c_int {
    if smp_init_busy() == 0 || now.wrapping_sub(bsmp.t0) <= 30000000 as uint32_t {
        return 0 as ::core::ffi::c_int;
    }
    bsmp.st = S_IDLE as ::core::ffi::c_int as uint8_t;
    smp_passkey = 0xffffffff as ::core::ffi::c_uint as uint32_t;
    return 1 as ::core::ffi::c_int;
}
unsafe extern "C" fn ble_central_passkey() -> uint32_t {
    return if bsmp.init as ::core::ffi::c_int != 0 && smp_init_busy() != 0 {
        smp_passkey
    } else {
        0xffffffff as uint32_t
    };
}
unsafe extern "C" fn smp_pair_req(mut p: *const uint8_t) {
    let mut r: *mut uint8_t = &raw mut bsmp.pres as *mut uint8_t;
    ble_smp_reset();
    if (*p.offset(4 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint)
        < 7 as ::core::ffi::c_uint
        || *p.offset(4 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
            > 16 as ::core::ffi::c_uint
    {
        smp_fail(SMP_E_KEY_SIZE as ::core::ffi::c_int as uint8_t);
        return;
    }
    bsmp.bond = (*p.offset(3 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
        & 3 as ::core::ffi::c_uint
        == 0x1 as ::core::ffi::c_uint) as ::core::ffi::c_int as uint8_t;
    bsmp.key_size = *p.offset(4 as ::core::ffi::c_int as isize);
    ble_cpy(&raw mut bsmp.preq as *mut uint8_t, p, 7 as uint32_t);
    *r.offset(0 as ::core::ffi::c_int as isize) = SMP_PAIR_RSP as ::core::ffi::c_int as uint8_t;
    *r.offset(1 as ::core::ffi::c_int as isize) = 0x3 as uint8_t;
    *r.offset(2 as ::core::ffi::c_int as isize) = 0 as uint8_t;
    *r.offset(3 as ::core::ffi::c_int as isize) = (if bsmp.bond as ::core::ffi::c_int != 0 {
        0x1 as ::core::ffi::c_uint
    } else {
        0 as ::core::ffi::c_uint
    }) as uint8_t;
    *r.offset(4 as ::core::ffi::c_int as isize) = 16 as uint8_t;
    *r.offset(5 as ::core::ffi::c_int as isize) = (if bsmp.bond as ::core::ffi::c_int != 0 {
        (*p.offset(5 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
            & (0x1 as ::core::ffi::c_uint
                | 0x2 as ::core::ffi::c_uint
                | 0x4 as ::core::ffi::c_uint)) as uint8_t as ::core::ffi::c_uint
    } else {
        0 as ::core::ffi::c_uint
    }) as uint8_t;
    *r.offset(6 as ::core::ffi::c_int as isize) = (if bsmp.bond as ::core::ffi::c_int != 0 {
        (*p.offset(6 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
            & (0x1 as ::core::ffi::c_uint | 0x2 as ::core::ffi::c_uint)) as uint8_t
            as ::core::ffi::c_uint
    } else {
        0 as ::core::ffi::c_uint
    }) as uint8_t;
    bsmp.theirs = *r.offset(5 as ::core::ffi::c_int as isize);
    bsmp.ours = *r.offset(6 as ::core::ffi::c_int as isize);
    smp_send(r, 7 as uint16_t);
    bsmp.st = S_CONFIRM as ::core::ffi::c_int as uint8_t;
}
unsafe extern "C" fn smp_confirm(mut p: *const uint8_t) {
    let mut c: [uint8_t; 17] = [0; 17];
    ble_cpy(
        &raw mut bsmp.mconf as *mut uint8_t,
        p.offset(1 as ::core::ffi::c_int as isize),
        16 as uint32_t,
    );
    ble_hw_rand(&raw mut bsmp.srand as *mut uint8_t, 16 as uint8_t);
    c[0 as ::core::ffi::c_int as usize] = SMP_CONFIRM as ::core::ffi::c_int as uint8_t;
    smp_c1(
        &raw mut bsmp.srand as *mut uint8_t as *const uint8_t,
        (&raw mut c as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize),
    );
    smp_send(&raw mut c as *mut uint8_t, 17 as uint16_t);
    bsmp.st = S_RANDOM as ::core::ffi::c_int as uint8_t;
}
unsafe extern "C" fn smp_random(mut p: *const uint8_t) {
    static mut tk: [uint8_t; 16] = [
        0 as ::core::ffi::c_int as uint8_t,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
    ];
    let mut c: [uint8_t; 17] = [0; 17];
    smp_c1(
        p.offset(1 as ::core::ffi::c_int as isize),
        (&raw mut c as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize),
    );
    if ble_eq(
        (&raw mut c as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize),
        &raw mut bsmp.mconf as *mut uint8_t,
        16 as uint32_t,
    ) == 0
    {
        bsmp.st = S_IDLE as ::core::ffi::c_int as uint8_t;
        smp_fail(SMP_E_CONFIRM as ::core::ffi::c_int as uint8_t);
        return;
    }
    c[0 as ::core::ffi::c_int as usize] = SMP_RANDOM as ::core::ffi::c_int as uint8_t;
    ble_cpy(
        (&raw mut c as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize),
        &raw mut bsmp.srand as *mut uint8_t,
        16 as uint32_t,
    );
    smp_send(&raw mut c as *mut uint8_t, 17 as uint16_t);
    ble_smp_s1(
        &raw const tk as *const uint8_t,
        &raw mut bsmp.srand as *mut uint8_t as *const uint8_t,
        p.offset(1 as ::core::ffi::c_int as isize),
        &raw mut bsmp.stk as *mut uint8_t,
    );
    smp_cut(&raw mut bsmp.stk as *mut uint8_t);
    bsmp.st = S_ENC as ::core::ffi::c_int as uint8_t;
}
unsafe extern "C" fn smp_done_if() {
    if bsmp.st as ::core::ffi::c_int == S_KEYS as ::core::ffi::c_int && bsmp.theirs == 0 {
        bsmp.st = S_IDLE as ::core::ffi::c_int as uint8_t;
    }
}
unsafe extern "C" fn smp_our_keys() {
    let mut e: [uint8_t; 17] = [0; 17];
    let mut m: [uint8_t; 11] = [0; 11];
    if bsmp.ours as ::core::ffi::c_uint & 0x1 as ::core::ffi::c_uint != 0 {
        e[0 as ::core::ffi::c_int as usize] = SMP_ENC_INFO as ::core::ffi::c_int as uint8_t;
        ble_hw_rand(
            (&raw mut e as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize),
            16 as uint8_t,
        );
        smp_cut((&raw mut e as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize));
        m[0 as ::core::ffi::c_int as usize] = SMP_MASTER_ID as ::core::ffi::c_int as uint8_t;
        ble_hw_rand(
            (&raw mut m as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize),
            10 as uint8_t,
        );
        smp_send(&raw mut e as *mut uint8_t, 17 as uint16_t);
        smp_send(&raw mut m as *mut uint8_t, 11 as uint16_t);
        ble_host_set_key(
            (&raw mut m as *mut uint8_t).offset(3 as ::core::ffi::c_int as isize) as *const uint8_t,
            ble_rd16((&raw mut m as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize)),
            (&raw mut e as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize) as *const uint8_t,
        );
        ble_app_bond(
            (&raw mut m as *mut uint8_t).offset(3 as ::core::ffi::c_int as isize) as *const uint8_t,
            ble_rd16((&raw mut m as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize)),
            (&raw mut e as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize) as *const uint8_t,
        );
    }
    if bsmp.ours as ::core::ffi::c_uint & 0x2 as ::core::ffi::c_uint != 0 {
        let mut own: [uint8_t; 6] = [0; 6];
        let mut peer: [uint8_t; 6] = [0; 6];
        let mut t: uint8_t =
            ble_ll_addrs(&raw mut own as *mut uint8_t, &raw mut peer as *mut uint8_t);
        e[0 as ::core::ffi::c_int as usize] = SMP_ID_INFO as ::core::ffi::c_int as uint8_t;
        smp_own_irk((&raw mut e as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize));
        m[0 as ::core::ffi::c_int as usize] = SMP_ID_ADDR as ::core::ffi::c_int as uint8_t;
        m[1 as ::core::ffi::c_int as usize] =
            (t as ::core::ffi::c_uint & 1 as ::core::ffi::c_uint) as uint8_t;
        ble_cpy(
            (&raw mut m as *mut uint8_t).offset(2 as ::core::ffi::c_int as isize),
            &raw mut own as *mut uint8_t,
            6 as uint32_t,
        );
        smp_send(&raw mut e as *mut uint8_t, 17 as uint16_t);
        smp_send(&raw mut m as *mut uint8_t, 8 as uint16_t);
    }
    bsmp.ours = 0 as uint8_t;
}
unsafe extern "C" fn ble_host_encrypted() {
    if ble_ll_central() != 0 {
        smp_init_encrypted();
        return;
    }
    if bsmp.st as ::core::ffi::c_int != S_ENC as ::core::ffi::c_int {
        return;
    }
    bsmp.st = S_KEYS as ::core::ffi::c_int as uint8_t;
    smp_our_keys();
    smp_done_if();
}
unsafe extern "C" fn ble_smp_stk(
    mut rand: *const uint8_t,
    mut ediv: uint16_t,
    mut ltk: *mut uint8_t,
) -> ::core::ffi::c_int {
    static mut zero: [uint8_t; 8] = [0 as ::core::ffi::c_int as uint8_t, 0, 0, 0, 0, 0, 0, 0];
    if bsmp.st as ::core::ffi::c_int != S_ENC as ::core::ffi::c_int
        || ediv as ::core::ffi::c_int != 0
        || ble_eq(
            rand as *const uint8_t,
            &raw const zero as *const uint8_t,
            8 as uint32_t,
        ) == 0
    {
        return 0 as ::core::ffi::c_int;
    }
    ble_cpy(
        ltk as *mut uint8_t,
        &raw mut bsmp.stk as *mut uint8_t,
        16 as uint32_t,
    );
    return 1 as ::core::ffi::c_int;
}
unsafe extern "C" fn smp_their_key(mut p: *const uint8_t) {
    let mut op: uint8_t = *p.offset(0 as ::core::ffi::c_int as isize);
    if bsmp.st as ::core::ffi::c_int != S_KEYS as ::core::ffi::c_int {
        return;
    }
    if op as ::core::ffi::c_int == SMP_ID_INFO as ::core::ffi::c_int {
        ble_cpy(
            &raw mut bsmp.irk as *mut uint8_t,
            p.offset(1 as ::core::ffi::c_int as isize),
            16 as uint32_t,
        );
        bsmp.has_irk = 1 as uint8_t;
    } else if op as ::core::ffi::c_int == SMP_ID_ADDR as ::core::ffi::c_int
        && bsmp.has_irk as ::core::ffi::c_int != 0
        && bsmp.theirs as ::core::ffi::c_uint & 0x2 as ::core::ffi::c_uint != 0
    {
        ble_app_peer_id(
            &raw mut bsmp.irk as *mut uint8_t as *const uint8_t,
            p.offset(2 as ::core::ffi::c_int as isize),
            (*p.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
                & 1 as ::core::ffi::c_uint) as uint8_t,
        );
    }
    if op as ::core::ffi::c_int == SMP_MASTER_ID as ::core::ffi::c_int {
        bsmp.theirs = (bsmp.theirs as ::core::ffi::c_int
            & !(0x1 as ::core::ffi::c_uint) as uint8_t as ::core::ffi::c_int)
            as uint8_t;
    } else if op as ::core::ffi::c_int == SMP_ID_ADDR as ::core::ffi::c_int {
        bsmp.theirs = (bsmp.theirs as ::core::ffi::c_int
            & !(0x2 as ::core::ffi::c_uint) as uint8_t as ::core::ffi::c_int)
            as uint8_t;
    } else if op as ::core::ffi::c_int == SMP_SIGN_INFO as ::core::ffi::c_int {
        bsmp.theirs = (bsmp.theirs as ::core::ffi::c_int
            & !(0x4 as ::core::ffi::c_uint) as uint8_t as ::core::ffi::c_int)
            as uint8_t;
    }
    smp_done_if();
}
static mut SMP_LEN: [uint8_t; 12] = [
    0 as ::core::ffi::c_int as uint8_t,
    7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    17 as ::core::ffi::c_int as uint8_t,
    17 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    17 as ::core::ffi::c_int as uint8_t,
    11 as ::core::ffi::c_int as uint8_t,
    17 as ::core::ffi::c_int as uint8_t,
    8 as ::core::ffi::c_int as uint8_t,
    17 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
];
unsafe extern "C" fn ble_smp_rx(mut p: *const uint8_t, mut n: uint16_t) {
    let mut op: uint8_t = 0;
    if n == 0 {
        return;
    }
    op = *p.offset(0 as ::core::ffi::c_int as isize);
    if fm1_ble_pairing_allowed() == 0 {
        if ble_ll_central() != 0 {
            if op as ::core::ffi::c_int == SMP_SEC_REQ as ::core::ffi::c_int {
                smp_fail(SMP_E_NOT_SUPP as ::core::ffi::c_int as uint8_t);
                fm1_ble_need_pair();
            }
        } else if op as ::core::ffi::c_int == SMP_PAIR_REQ as ::core::ffi::c_int {
            smp_fail(SMP_E_NOT_SUPP as ::core::ffi::c_int as uint8_t);
        }
        return;
    }
    if ble_ll_central() != 0 {
        smp_init_rx(p, n);
        return;
    }
    if op as usize >= ::core::mem::size_of::<[uint8_t; 12]>() as usize || SMP_LEN[op as usize] == 0
    {
        if op as ::core::ffi::c_int != SMP_SEC_REQ as ::core::ffi::c_int
            && op as ::core::ffi::c_int != SMP_PAIR_RSP as ::core::ffi::c_int
        {
            smp_fail(SMP_E_CMD as ::core::ffi::c_int as uint8_t);
        }
        return;
    }
    if n as ::core::ffi::c_int != SMP_LEN[op as usize] as ::core::ffi::c_int {
        bsmp.st = S_IDLE as ::core::ffi::c_int as uint8_t;
        smp_fail(SMP_E_INVALID as ::core::ffi::c_int as uint8_t);
        return;
    }
    match op as ::core::ffi::c_int {
        1 => {
            smp_pair_req(p);
            return;
        }
        3 | 4 => {
            if bsmp.st as ::core::ffi::c_int
                != (if op as ::core::ffi::c_int == SMP_CONFIRM as ::core::ffi::c_int {
                    S_CONFIRM as ::core::ffi::c_int
                } else {
                    S_RANDOM as ::core::ffi::c_int
                })
            {
                bsmp.st = S_IDLE as ::core::ffi::c_int as uint8_t;
                smp_fail(SMP_E_UNSPEC as ::core::ffi::c_int as uint8_t);
                return;
            }
            if op as ::core::ffi::c_int == SMP_CONFIRM as ::core::ffi::c_int {
                smp_confirm(p);
            } else {
                smp_random(p);
            }
            return;
        }
        5 => {
            bsmp.st = S_IDLE as ::core::ffi::c_int as uint8_t;
            return;
        }
        _ => {
            smp_their_key(p);
            return;
        }
    };
}
static mut bhs: C2RustUnnamed_13 = C2RustUnnamed_13 {
    rx: [0; 251],
    have: 0,
    need: 0,
    skip: 0,
    sig_id: 0,
    fast: 0,
    audio: 0,
    slow: 0,
    asked: 0,
    ask_us: 0,
};
static mut bgap: C2RustUnnamed_15 = C2RustUnnamed_15 { s: [0; 29], n: 0 };
unsafe extern "C" fn gap_name(mut addr: *const uint8_t) {
    static mut base: [::core::ffi::c_char; 6] =
        unsafe { ::core::mem::transmute::<[u8; 6], [::core::ffi::c_char; 6]>(*b"FM-1 \0") };
    static mut HEX: [::core::ffi::c_char; 17] = unsafe {
        ::core::mem::transmute::<[u8; 17], [::core::ffi::c_char; 17]>(*b"0123456789ABCDEF\0")
    };
    let mut n: uint32_t = (::core::mem::size_of::<[::core::ffi::c_char; 6]>() as uint32_t)
        .wrapping_sub(1 as uint32_t);
    if n > (29 as uint32_t).wrapping_sub(
        (if 1 as ::core::ffi::c_int != 0 {
            4 as uint32_t
        } else {
            0 as uint32_t
        }),
    ) {
        n = (29 as ::core::ffi::c_uint).wrapping_sub(
            (if 1 as ::core::ffi::c_int != 0 {
                4 as ::core::ffi::c_uint
            } else {
                0 as ::core::ffi::c_uint
            }),
        ) as uint32_t;
    }
    ble_cpy(
        &raw mut bgap.s as *mut ::core::ffi::c_char as *mut uint8_t,
        &raw const base as *const ::core::ffi::c_char as *const uint8_t,
        n,
    );
    let fresh25 = n;
    n = n.wrapping_add(1);
    bgap.s[fresh25 as usize] = HEX[(*addr.offset(1 as ::core::ffi::c_int as isize)
        as ::core::ffi::c_int
        >> 4 as ::core::ffi::c_int) as usize];
    let fresh26 = n;
    n = n.wrapping_add(1);
    bgap.s[fresh26 as usize] = HEX[(*addr.offset(1 as ::core::ffi::c_int as isize)
        as ::core::ffi::c_uint
        & 15 as ::core::ffi::c_uint) as usize];
    let fresh27 = n;
    n = n.wrapping_add(1);
    bgap.s[fresh27 as usize] = HEX[(*addr.offset(0 as ::core::ffi::c_int as isize)
        as ::core::ffi::c_int
        >> 4 as ::core::ffi::c_int) as usize];
    let fresh28 = n;
    n = n.wrapping_add(1);
    bgap.s[fresh28 as usize] = HEX[(*addr.offset(0 as ::core::ffi::c_int as isize)
        as ::core::ffi::c_uint
        & 15 as ::core::ffi::c_uint) as usize];
    bgap.n = n as uint8_t;
}
unsafe extern "C" fn ble_gap_name(mut p: *mut *const uint8_t) -> uint8_t {
    *p = &raw mut bgap.s as *mut ::core::ffi::c_char as *const uint8_t;
    return bgap.n;
}
unsafe extern "C" fn ble_init(mut addr: *const uint8_t, mut addr_random: uint8_t) {
    let mut ad: [uint8_t; 21] = [0; 21];
    let mut sr: [uint8_t; 31] = [0; 31];
    let mut n: uint8_t = 0;
    ad[0 as ::core::ffi::c_int as usize] = 2 as uint8_t;
    ad[1 as ::core::ffi::c_int as usize] = 0x1 as uint8_t;
    ad[2 as ::core::ffi::c_int as usize] = 0x6 as uint8_t;
    ad[3 as ::core::ffi::c_int as usize] = 17 as uint8_t;
    ad[4 as ::core::ffi::c_int as usize] = 0x7 as uint8_t;
    ble_cpy(
        (&raw mut ad as *mut uint8_t).offset(5 as ::core::ffi::c_int as isize),
        &raw const BLE_UUID_MIDI_SVC as *const uint8_t,
        16 as uint32_t,
    );
    gap_name(addr);
    n = bgap.n;
    sr[0 as ::core::ffi::c_int as usize] =
        (n as ::core::ffi::c_uint).wrapping_add(1 as ::core::ffi::c_uint) as uint8_t;
    sr[1 as ::core::ffi::c_int as usize] = 0x9 as uint8_t;
    ble_cpy(
        (&raw mut sr as *mut uint8_t).offset(2 as ::core::ffi::c_int as isize),
        &raw mut bgap.s as *mut ::core::ffi::c_char as *const uint8_t,
        n as uint32_t,
    );
    ble_ll_init(addr, addr_random);
    ble_ll_set_adv_data(
        &raw mut ad as *mut uint8_t,
        ::core::mem::size_of::<[uint8_t; 21]>() as uint8_t,
        &raw mut sr as *mut uint8_t,
        (n as ::core::ffi::c_uint).wrapping_add(2 as ::core::ffi::c_uint) as uint8_t,
    );
    ble_att_reset();
}
unsafe extern "C" fn ble_enable(mut on: ::core::ffi::c_int) {
    ble_ll_enable(on);
}
unsafe extern "C" fn ble_connected() -> ::core::ffi::c_int {
    return ble_ll_connected();
}
unsafe extern "C" fn ble_host_connected() {
    bhs.skip = 0 as uint16_t;
    bhs.need = bhs.skip;
    bhs.have = bhs.need;
    bhs.asked = 0 as uint8_t;
    bhs.slow = bhs.asked;
    bhs.fast = bhs.slow;
    ble_att_reset();
    ble_smp_connected();
    ble_central_connected();
    ble_app_state();
}
unsafe extern "C" fn ble_host_disconnected(mut reason: uint8_t) {
    bhs.skip = 0 as uint16_t;
    bhs.need = bhs.skip;
    bhs.have = bhs.need;
    ble_att_reset();
    ble_smp_reset();
    ble_central_disconnected(reason);
    ble_app_state();
}
unsafe extern "C" fn sig_send(
    mut code: uint8_t,
    mut id: uint8_t,
    mut d: *const uint8_t,
    mut n: uint16_t,
) -> ::core::ffi::c_int {
    let mut p: [uint8_t; 12] = [0; 12];
    p[0 as ::core::ffi::c_int as usize] = code;
    p[1 as ::core::ffi::c_int as usize] = id;
    ble_wr16(
        (&raw mut p as *mut uint8_t).offset(2 as ::core::ffi::c_int as isize),
        n as uint32_t,
    );
    ble_cpy(
        (&raw mut p as *mut uint8_t).offset(4 as ::core::ffi::c_int as isize),
        d,
        n as uint32_t,
    );
    return ble_ll_send(
        L2CAP_CID_SIG as ::core::ffi::c_int as uint16_t,
        &raw mut p as *mut uint8_t,
        (4 as ::core::ffi::c_uint).wrapping_add(n as ::core::ffi::c_uint) as uint16_t,
    );
}
unsafe extern "C" fn sig_conn_params(
    mut lo: uint16_t,
    mut hi: uint16_t,
    mut timeout: uint16_t,
) -> ::core::ffi::c_int {
    let mut d: [uint8_t; 8] = [0; 8];
    ble_wr16(&raw mut d as *mut uint8_t, lo as uint32_t);
    ble_wr16(
        (&raw mut d as *mut uint8_t).offset(2 as ::core::ffi::c_int as isize),
        hi as uint32_t,
    );
    ble_wr16(
        (&raw mut d as *mut uint8_t).offset(4 as ::core::ffi::c_int as isize),
        0 as uint32_t,
    );
    ble_wr16(
        (&raw mut d as *mut uint8_t).offset(6 as ::core::ffi::c_int as isize),
        timeout as uint32_t,
    );
    bhs.sig_id = bhs.sig_id.wrapping_add(1);
    if bhs.sig_id == 0 {
        bhs.sig_id = 1 as uint8_t;
    }
    return sig_send(
        0x12 as uint8_t,
        bhs.sig_id,
        &raw mut d as *mut uint8_t,
        8 as uint16_t,
    );
}
unsafe extern "C" fn ble_sig_want_fast() {
    let mut iv: uint16_t = ble_ll_interval();
    if ble_ll_central() != 0 {
        return;
    }
    if bhs.fast as ::core::ffi::c_int != 0 || iv == 0 {
        return;
    }
    bhs.fast = 3 as uint8_t;
    if (iv as ::core::ffi::c_uint) < 6 as ::core::ffi::c_uint
        || iv as ::core::ffi::c_uint > 9 as ::core::ffi::c_uint
    {
        bhs.fast = 1 as uint8_t;
        sig_conn_params(6 as uint16_t, 9 as uint16_t, 100 as uint16_t);
    }
}
unsafe extern "C" fn ble_host_audio() -> ::core::ffi::c_int {
    return bhs.audio as ::core::ffi::c_int;
}
unsafe extern "C" fn sig_rx(mut p: *const uint8_t, mut n: uint16_t) {
    let mut code: uint8_t = 0;
    let mut id: uint8_t = 0;
    let mut d: [uint8_t; 2] = [
        0 as ::core::ffi::c_int as uint8_t,
        0 as ::core::ffi::c_int as uint8_t,
    ];
    if (n as ::core::ffi::c_uint) < 4 as ::core::ffi::c_uint
        || (ble_rd16(p.offset(2 as ::core::ffi::c_int as isize)) as uint32_t)
            .wrapping_add(4 as uint32_t)
            > n as uint32_t
        || *p.offset(1 as ::core::ffi::c_int as isize) == 0
    {
        return;
    }
    code = *p.offset(0 as ::core::ffi::c_int as isize);
    id = *p.offset(1 as ::core::ffi::c_int as isize);
    match code as ::core::ffi::c_int {
        19 => {
            if id as ::core::ffi::c_int != bhs.sig_id as ::core::ffi::c_int
                || (n as ::core::ffi::c_uint) < 6 as ::core::ffi::c_uint
            {
                return;
            }
            if ble_rd16(p.offset(4 as ::core::ffi::c_int as isize)) as ::core::ffi::c_int != 0
                && bhs.fast as ::core::ffi::c_int == 1 as ::core::ffi::c_int
                && 12 as ::core::ffi::c_uint > 0 as ::core::ffi::c_uint
            {
                bhs.fast = 2 as uint8_t;
                sig_conn_params(12 as uint16_t, 12 as uint16_t, 100 as uint16_t);
            } else {
                bhs.fast = 3 as uint8_t;
            }
            return;
        }
        1 => {
            if id as ::core::ffi::c_int == bhs.sig_id as ::core::ffi::c_int {
                bhs.fast = 3 as uint8_t;
            }
            return;
        }
        7 | 21 | 22 | 24 | 26 => return,
        18 => {
            if ble_ll_central() != 0 {
                d[0 as ::core::ffi::c_int as usize] = ble_central_sig(
                    p.offset(4 as ::core::ffi::c_int as isize),
                    (n as ::core::ffi::c_uint).wrapping_sub(4 as ::core::ffi::c_uint) as uint16_t,
                );
                sig_send(
                    0x13 as uint8_t,
                    id,
                    &raw mut d as *mut uint8_t,
                    2 as uint16_t,
                );
            } else {
                sig_send(
                    0x1 as uint8_t,
                    id,
                    &raw mut d as *mut uint8_t,
                    2 as uint16_t,
                );
            }
            return;
        }
        _ => {
            sig_send(
                0x1 as uint8_t,
                id,
                &raw mut d as *mut uint8_t,
                2 as uint16_t,
            );
            return;
        }
    };
}
unsafe extern "C" fn l2cap_frame(mut f: *const uint8_t, mut n: uint16_t) {
    let mut cid: uint16_t = ble_rd16(f.offset(2 as ::core::ffi::c_int as isize));
    cid as ::core::ffi::c_int >= L2CAP_CID_ATT as ::core::ffi::c_int
        && cid as ::core::ffi::c_int <= L2CAP_CID_SMP as ::core::ffi::c_int;
    if cid as ::core::ffi::c_int == L2CAP_CID_ATT as ::core::ffi::c_int {
        ble_att_rx(
            f.offset(4 as ::core::ffi::c_int as isize),
            (n as ::core::ffi::c_uint).wrapping_sub(4 as ::core::ffi::c_uint) as uint16_t,
        );
    } else if cid as ::core::ffi::c_int == L2CAP_CID_SIG as ::core::ffi::c_int {
        sig_rx(
            f.offset(4 as ::core::ffi::c_int as isize),
            (n as ::core::ffi::c_uint).wrapping_sub(4 as ::core::ffi::c_uint) as uint16_t,
        );
    } else if cid as ::core::ffi::c_int == L2CAP_CID_SMP as ::core::ffi::c_int {
        ble_smp_rx(
            f.offset(4 as ::core::ffi::c_int as isize),
            (n as ::core::ffi::c_uint).wrapping_sub(4 as ::core::ffi::c_uint) as uint16_t,
        );
    }
}
unsafe extern "C" fn ble_host_rx(mut p: *const uint8_t, mut len: uint8_t, mut start: uint8_t) {
    let mut take: uint32_t = 0;
    if start != 0 {
        bhs.skip = 0 as uint16_t;
        bhs.need = bhs.skip;
        bhs.have = bhs.need;
        if (len as ::core::ffi::c_uint) < 2 as ::core::ffi::c_uint {
            return;
        }
        bhs.need =
            (ble_rd16(p) as ::core::ffi::c_uint).wrapping_add(4 as ::core::ffi::c_uint) as uint16_t;
        if bhs.need as usize > ::core::mem::size_of::<[uint8_t; 251]>() as usize {
            bhs.skip = (bhs.need as uint32_t)
                .wrapping_sub(ble_min(len as uint32_t, bhs.need as uint32_t))
                as uint16_t;
            bhs.need = 0 as uint16_t;
            return;
        }
    } else if bhs.skip != 0 {
        bhs.skip = (bhs.skip as uint32_t)
            .wrapping_sub(ble_min(len as uint32_t, bhs.skip as uint32_t))
            as uint16_t;
        return;
    } else if bhs.need == 0 {
        return;
    }
    take = ble_min(
        len as uint32_t,
        (bhs.need as ::core::ffi::c_int - bhs.have as ::core::ffi::c_int) as uint32_t,
    );
    ble_cpy(
        (&raw mut bhs.rx as *mut uint8_t).offset(bhs.have as ::core::ffi::c_int as isize),
        p,
        take,
    );
    bhs.have = (bhs.have as uint32_t).wrapping_add(take) as uint16_t;
    if bhs.have as ::core::ffi::c_uint >= 4 as ::core::ffi::c_uint
        && bhs.have as ::core::ffi::c_int == bhs.need as ::core::ffi::c_int
    {
        bhs.need = 0 as uint16_t;
        l2cap_frame(&raw mut bhs.rx as *mut uint8_t, bhs.have);
        bhs.have = 0 as uint16_t;
    }
}
unsafe extern "C" fn ble_host_event() {
    ble_central_event();
    ble_att_event();
}
static mut bhs_key: C2RustUnnamed_16 = C2RustUnnamed_16 {
    valid: 0,
    rand: [0; 8],
    ltk: [0; 16],
    ediv: 0,
};
unsafe extern "C" fn ble_host_set_key(
    mut rand: *const uint8_t,
    mut ediv: uint16_t,
    mut ltk: *const uint8_t,
) {
    ble_cpy(
        &raw mut bhs_key.rand as *mut uint8_t,
        rand as *const uint8_t,
        8 as uint32_t,
    );
    ble_cpy(
        &raw mut bhs_key.ltk as *mut uint8_t,
        ltk as *const uint8_t,
        16 as uint32_t,
    );
    bhs_key.ediv = ediv;
    bhs_key.valid = 1 as uint8_t;
}
unsafe extern "C" fn ble_host_ltk(
    mut rand: *const uint8_t,
    mut ediv: uint16_t,
    mut ltk: *mut uint8_t,
) -> ::core::ffi::c_int {
    if ble_smp_stk(rand, ediv, ltk) != 0 {
        return 1 as ::core::ffi::c_int;
    }
    if bhs_key.valid == 0
        || ediv as ::core::ffi::c_int != bhs_key.ediv as ::core::ffi::c_int
        || ble_eq(
            rand as *const uint8_t,
            &raw mut bhs_key.rand as *mut uint8_t,
            8 as uint32_t,
        ) == 0
    {
        return 0 as ::core::ffi::c_int;
    }
    ble_cpy(
        ltk as *mut uint8_t,
        &raw mut bhs_key.ltk as *mut uint8_t,
        16 as uint32_t,
    );
    return 1 as ::core::ffi::c_int;
}
static mut ATT_UUID_MIDI_IO: [uint8_t; 16] = [
    0xf3 as ::core::ffi::c_int as uint8_t,
    0x6b as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x9d as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0xf2 as ::core::ffi::c_int as uint8_t,
    0xa9 as ::core::ffi::c_int as uint8_t,
    0xa1 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0x41 as ::core::ffi::c_int as uint8_t,
    0x68 as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0xdb as ::core::ffi::c_int as uint8_t,
    0xe5 as ::core::ffi::c_int as uint8_t,
    0x72 as ::core::ffi::c_int as uint8_t,
    0x77 as ::core::ffi::c_int as uint8_t,
];
static mut ATT_BASE: [uint8_t; 16] = [
    0xfb as ::core::ffi::c_int as uint8_t,
    0x34 as ::core::ffi::c_int as uint8_t,
    0x9b as ::core::ffi::c_int as uint8_t,
    0x5f as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
];
static mut V_GAP: [uint8_t; 2] = [
    0 as ::core::ffi::c_int as uint8_t,
    0x18 as ::core::ffi::c_int as uint8_t,
];
static mut V_GATT: [uint8_t; 2] = [
    0x1 as ::core::ffi::c_int as uint8_t,
    0x18 as ::core::ffi::c_int as uint8_t,
];
static mut V_NAME_D: [uint8_t; 5] = [
    0x2 as ::core::ffi::c_int as uint8_t,
    H_NAME as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2a as ::core::ffi::c_int as uint8_t,
];
static mut V_APP_D: [uint8_t; 5] = [
    0x2 as ::core::ffi::c_int as uint8_t,
    H_APP as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2a as ::core::ffi::c_int as uint8_t,
];
static mut V_PPCP_D: [uint8_t; 5] = [
    0x2 as ::core::ffi::c_int as uint8_t,
    H_PPCP as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x2a as ::core::ffi::c_int as uint8_t,
];
static mut V_SC_D: [uint8_t; 5] = [
    0x20 as ::core::ffi::c_int as uint8_t,
    H_SC as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x2a as ::core::ffi::c_int as uint8_t,
];
static mut V_APP: [uint8_t; 2] = [
    (0 as ::core::ffi::c_uint & 0xff as ::core::ffi::c_uint) as uint8_t,
    (0 as ::core::ffi::c_uint >> 8 as ::core::ffi::c_int) as uint8_t,
];
static mut V_PPCP: [uint8_t; 8] = [
    (6 as ::core::ffi::c_uint & 0xff as ::core::ffi::c_uint) as uint8_t,
    (6 as ::core::ffi::c_uint >> 8 as ::core::ffi::c_int) as uint8_t,
    (9 as ::core::ffi::c_uint & 0xff as ::core::ffi::c_uint) as uint8_t,
    (9 as ::core::ffi::c_uint >> 8 as ::core::ffi::c_int) as uint8_t,
    (0 as ::core::ffi::c_uint & 0xff as ::core::ffi::c_uint) as uint8_t,
    (0 as ::core::ffi::c_uint >> 8 as ::core::ffi::c_int) as uint8_t,
    (100 as ::core::ffi::c_uint & 0xff as ::core::ffi::c_uint) as uint8_t,
    (100 as ::core::ffi::c_uint >> 8 as ::core::ffi::c_int) as uint8_t,
];
static mut V_SC: [uint8_t; 4] = [
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
];
static mut V_MIDI_D: [uint8_t; 19] = [
    0x16 as ::core::ffi::c_int as uint8_t,
    H_MIDI_IO as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xf3 as ::core::ffi::c_int as uint8_t,
    0x6b as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x9d as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0xf2 as ::core::ffi::c_int as uint8_t,
    0xa9 as ::core::ffi::c_int as uint8_t,
    0xa1 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0x41 as ::core::ffi::c_int as uint8_t,
    0x68 as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0xdb as ::core::ffi::c_int as uint8_t,
    0xe5 as ::core::ffi::c_int as uint8_t,
    0x72 as ::core::ffi::c_int as uint8_t,
    0x77 as ::core::ffi::c_int as uint8_t,
];
static mut ATT_DB: [C2RustUnnamed_14; 16] = unsafe {
    [
        C2RustUnnamed_14 {
            type_0: 0 as uint16_t,
            flags: 0 as uint8_t,
            len: 0 as uint8_t,
            val: ::core::ptr::null::<uint8_t>(),
        },
        C2RustUnnamed_14 {
            type_0: 0x2800 as uint16_t,
            flags: (A_R as ::core::ffi::c_int | A_SVC as ::core::ffi::c_int) as uint8_t,
            len: 2 as uint8_t,
            val: &raw const V_GAP as *const uint8_t,
        },
        C2RustUnnamed_14 {
            type_0: 0x2803 as uint16_t,
            flags: A_R as ::core::ffi::c_int as uint8_t,
            len: 5 as uint8_t,
            val: &raw const V_NAME_D as *const uint8_t,
        },
        C2RustUnnamed_14 {
            type_0: 0x2a00 as uint16_t,
            flags: A_R as ::core::ffi::c_int as uint8_t,
            len: 1 as uint8_t,
            val: ::core::ptr::null::<uint8_t>(),
        },
        C2RustUnnamed_14 {
            type_0: 0x2803 as uint16_t,
            flags: A_R as ::core::ffi::c_int as uint8_t,
            len: 5 as uint8_t,
            val: &raw const V_APP_D as *const uint8_t,
        },
        C2RustUnnamed_14 {
            type_0: 0x2a01 as uint16_t,
            flags: A_R as ::core::ffi::c_int as uint8_t,
            len: 2 as uint8_t,
            val: &raw const V_APP as *const uint8_t,
        },
        C2RustUnnamed_14 {
            type_0: 0x2803 as uint16_t,
            flags: A_R as ::core::ffi::c_int as uint8_t,
            len: 5 as uint8_t,
            val: &raw const V_PPCP_D as *const uint8_t,
        },
        C2RustUnnamed_14 {
            type_0: 0x2a04 as uint16_t,
            flags: A_R as ::core::ffi::c_int as uint8_t,
            len: 8 as uint8_t,
            val: &raw const V_PPCP as *const uint8_t,
        },
        C2RustUnnamed_14 {
            type_0: 0x2800 as uint16_t,
            flags: (A_R as ::core::ffi::c_int | A_SVC as ::core::ffi::c_int) as uint8_t,
            len: 2 as uint8_t,
            val: &raw const V_GATT as *const uint8_t,
        },
        C2RustUnnamed_14 {
            type_0: 0x2803 as uint16_t,
            flags: A_R as ::core::ffi::c_int as uint8_t,
            len: 5 as uint8_t,
            val: &raw const V_SC_D as *const uint8_t,
        },
        C2RustUnnamed_14 {
            type_0: 0x2a05 as uint16_t,
            flags: 0 as uint8_t,
            len: 4 as uint8_t,
            val: &raw const V_SC as *const uint8_t,
        },
        C2RustUnnamed_14 {
            type_0: 0x2902 as uint16_t,
            flags: (A_R as ::core::ffi::c_int | A_W as ::core::ffi::c_int) as uint8_t,
            len: 2 as uint8_t,
            val: ::core::ptr::null::<uint8_t>(),
        },
        C2RustUnnamed_14 {
            type_0: 0x2800 as uint16_t,
            flags: (A_R as ::core::ffi::c_int | A_SVC as ::core::ffi::c_int) as uint8_t,
            len: 16 as uint8_t,
            val: &raw const BLE_UUID_MIDI_SVC as *const uint8_t,
        },
        C2RustUnnamed_14 {
            type_0: 0x2803 as uint16_t,
            flags: A_R as ::core::ffi::c_int as uint8_t,
            len: 19 as uint8_t,
            val: &raw const V_MIDI_D as *const uint8_t,
        },
        C2RustUnnamed_14 {
            type_0: 0 as uint16_t,
            flags: (A_R as ::core::ffi::c_int
                | A_W as ::core::ffi::c_int
                | A_128 as ::core::ffi::c_int) as uint8_t,
            len: 0 as uint8_t,
            val: ::core::ptr::null::<uint8_t>(),
        },
        C2RustUnnamed_14 {
            type_0: 0x2902 as uint16_t,
            flags: (A_R as ::core::ffi::c_int | A_W as ::core::ffi::c_int) as uint8_t,
            len: 2 as uint8_t,
            val: ::core::ptr::null::<uint8_t>(),
        },
    ]
};
static mut batt: C2RustUnnamed_10 = C2RustUnnamed_10 {
    mtu: 0,
    ccc_sc: 0,
    ccc_midi: 0,
    sc_due: 0,
    ind_wait: 0,
    enc: ble_midi_enc {
        buf: ::core::ptr::null::<uint8_t>() as *mut uint8_t,
        cap: 0,
        len: 0,
        hi: 0,
        lo: 0,
        rs: 0,
        sysex: 0,
    },
    dec: ble_midi_dec {
        rs: 0,
        need: 0,
        got: 0,
        d: [0; 2],
        cur: 0,
        sysex: 0,
        sx_n: 0,
        sx: [0; 3],
    },
    buf: [0; 247],
    dyn_0: [0; 2],
};
unsafe extern "C" fn ble_att_reset() {
    batt.mtu = 23 as uint16_t;
    batt.ind_wait = 0 as uint8_t;
    batt.sc_due = batt.ind_wait;
    batt.ccc_midi = batt.sc_due;
    batt.ccc_sc = batt.ccc_midi;
    ble_midi_enc_reset(&raw mut batt.enc);
    ble_midi_dec_reset(&raw mut batt.dec);
}
unsafe extern "C" fn ble_midi_ready() -> ::core::ffi::c_int {
    if ble_ll_central() != 0 {
        return (ble_gattc_midi() as ::core::ffi::c_int != 0 as ::core::ffi::c_int)
            as ::core::ffi::c_int;
    }
    return (ble_ll_connected() != 0
        && batt.ccc_midi as ::core::ffi::c_uint & 1 as ::core::ffi::c_uint != 0)
        as ::core::ffi::c_int;
}
unsafe extern "C" fn ble_att_set_mtu(mut client_mtu: uint16_t) {
    batt.mtu = ble_min(
        if (client_mtu as ::core::ffi::c_uint) < 23 as ::core::ffi::c_uint {
            23 as uint32_t
        } else {
            client_mtu as uint32_t
        },
        247 as uint32_t,
    ) as uint16_t;
}
unsafe extern "C" fn att_send(mut n: uint16_t) {
    ble_ll_send(
        L2CAP_CID_ATT as ::core::ffi::c_int as uint16_t,
        &raw mut batt.buf as *mut uint8_t,
        n,
    );
}
unsafe extern "C" fn att_need_enc(mut h: uint16_t) -> ::core::ffi::c_int {
    return (0 as ::core::ffi::c_int != 0
        && (h as ::core::ffi::c_int == H_MIDI_IO as ::core::ffi::c_int
            || h as ::core::ffi::c_int == H_MIDI_CCC as ::core::ffi::c_int)
        && ble_ll_encrypted() == 0) as ::core::ffi::c_int;
}
unsafe extern "C" fn att_error(mut op: uint8_t, mut h: uint16_t, mut err: uint8_t) {
    batt.buf[0 as ::core::ffi::c_int as usize] = 0x1 as uint8_t;
    batt.buf[1 as ::core::ffi::c_int as usize] = op;
    ble_wr16(
        (&raw mut batt.buf as *mut uint8_t).offset(2 as ::core::ffi::c_int as isize),
        h as uint32_t,
    );
    batt.buf[4 as ::core::ffi::c_int as usize] = err;
    att_send(5 as uint16_t);
}
unsafe extern "C" fn att_len(mut h: uint16_t, mut v: *mut *const uint8_t) -> uint8_t {
    if !ATT_DB[h as usize].val.is_null() || ATT_DB[h as usize].len == 0 {
        *v = ATT_DB[h as usize].val;
        return ATT_DB[h as usize].len;
    }
    if h as ::core::ffi::c_int == H_NAME as ::core::ffi::c_int {
        return ble_gap_name(v);
    }
    batt.dyn_0[0 as ::core::ffi::c_int as usize] =
        (if h as ::core::ffi::c_int == H_SC_CCC as ::core::ffi::c_int {
            batt.ccc_sc as ::core::ffi::c_int
        } else {
            batt.ccc_midi as ::core::ffi::c_int
        }) as uint8_t;
    batt.dyn_0[1 as ::core::ffi::c_int as usize] = 0 as uint8_t;
    *v = &raw mut batt.dyn_0 as *mut uint8_t;
    return 2 as uint8_t;
}
unsafe extern "C" fn att_uuid16(mut u: *const uint8_t, mut n: uint16_t) -> uint16_t {
    if n as ::core::ffi::c_uint == 2 as ::core::ffi::c_uint {
        return ble_rd16(u);
    }
    if n as ::core::ffi::c_uint == 16 as ::core::ffi::c_uint
        && ble_eq(u, &raw const ATT_BASE as *const uint8_t, 12 as uint32_t) != 0
        && *u.offset(14 as ::core::ffi::c_int as isize) == 0
        && *u.offset(15 as ::core::ffi::c_int as isize) == 0
    {
        return ble_rd16(u.offset(12 as ::core::ffi::c_int as isize));
    }
    return 0 as uint16_t;
}
unsafe extern "C" fn att_type_is(
    mut h: uint16_t,
    mut u: *const uint8_t,
    mut n: uint16_t,
) -> ::core::ffi::c_int {
    if ATT_DB[h as usize].flags as ::core::ffi::c_int & A_128 as ::core::ffi::c_int != 0 {
        return (n as ::core::ffi::c_uint == 16 as ::core::ffi::c_uint
            && ble_eq(
                u,
                &raw const ATT_UUID_MIDI_IO as *const uint8_t,
                16 as uint32_t,
            ) != 0) as ::core::ffi::c_int;
    }
    return (ATT_DB[h as usize].type_0 as ::core::ffi::c_int
        == att_uuid16(u, n) as ::core::ffi::c_int
        && ATT_DB[h as usize].type_0 as ::core::ffi::c_int != 0) as ::core::ffi::c_int;
}
unsafe extern "C" fn att_group_end(mut h: uint16_t) -> uint16_t {
    while (h as ::core::ffi::c_int) < H_LAST as ::core::ffi::c_int
        && ATT_DB[(h as ::core::ffi::c_uint).wrapping_add(1 as ::core::ffi::c_uint) as usize].flags
            as ::core::ffi::c_int
            & A_SVC as ::core::ffi::c_int
            == 0
    {
        h = h.wrapping_add(1);
    }
    return h;
}
unsafe extern "C" fn att_range(
    mut p: *const uint8_t,
    mut s: *mut uint16_t,
    mut e: *mut uint16_t,
) -> ::core::ffi::c_int {
    *s = ble_rd16(p.offset(1 as ::core::ffi::c_int as isize));
    *e = ble_rd16(p.offset(3 as ::core::ffi::c_int as isize));
    if *s == 0 || *s as ::core::ffi::c_int > *e as ::core::ffi::c_int {
        att_error(
            *p.offset(0 as ::core::ffi::c_int as isize),
            *s,
            ATT_ERR_HANDLE as ::core::ffi::c_int as uint8_t,
        );
        return 0 as ::core::ffi::c_int;
    }
    return 1 as ::core::ffi::c_int;
}
unsafe extern "C" fn att_find_info(mut p: *const uint8_t) {
    let mut s: uint16_t = 0;
    let mut e: uint16_t = 0;
    let mut h: uint16_t = 0;
    let mut k: uint16_t = 2 as uint16_t;
    if att_range(p, &raw mut s, &raw mut e) == 0 {
        return;
    }
    batt.buf[0 as ::core::ffi::c_int as usize] = 0x5 as uint8_t;
    h = s;
    while h as ::core::ffi::c_int <= e as ::core::ffi::c_int
        && h as ::core::ffi::c_int <= H_LAST as ::core::ffi::c_int
    {
        let mut fmt: uint8_t =
            (if ATT_DB[h as usize].flags as ::core::ffi::c_int & A_128 as ::core::ffi::c_int != 0 {
                2 as ::core::ffi::c_uint
            } else {
                1 as ::core::ffi::c_uint
            }) as uint8_t;
        let mut ul: uint8_t = (if fmt as ::core::ffi::c_uint == 2 as ::core::ffi::c_uint {
            16 as ::core::ffi::c_uint
        } else {
            2 as ::core::ffi::c_uint
        }) as uint8_t;
        if k as ::core::ffi::c_uint == 2 as ::core::ffi::c_uint {
            batt.buf[1 as ::core::ffi::c_int as usize] = fmt;
        } else if batt.buf[1 as ::core::ffi::c_int as usize] as ::core::ffi::c_int
            != fmt as ::core::ffi::c_int
        {
            break;
        }
        if (k as ::core::ffi::c_uint)
            .wrapping_add(2 as ::core::ffi::c_uint)
            .wrapping_add(ul as ::core::ffi::c_uint)
            > batt.mtu as ::core::ffi::c_uint
        {
            break;
        }
        ble_wr16(
            (&raw mut batt.buf as *mut uint8_t).offset(k as ::core::ffi::c_int as isize),
            h as uint32_t,
        );
        if fmt as ::core::ffi::c_uint == 2 as ::core::ffi::c_uint {
            ble_cpy(
                (&raw mut batt.buf as *mut uint8_t)
                    .offset(k as ::core::ffi::c_int as isize)
                    .offset(2 as ::core::ffi::c_uint as isize),
                &raw const ATT_UUID_MIDI_IO as *const uint8_t,
                16 as uint32_t,
            );
        } else {
            ble_wr16(
                (&raw mut batt.buf as *mut uint8_t)
                    .offset(k as ::core::ffi::c_int as isize)
                    .offset(2 as ::core::ffi::c_uint as isize),
                ATT_DB[h as usize].type_0 as uint32_t,
            );
        }
        k = (k as ::core::ffi::c_uint)
            .wrapping_add(2 as ::core::ffi::c_uint)
            .wrapping_add(ul as ::core::ffi::c_uint) as uint16_t;
        h = h.wrapping_add(1);
    }
    if k as ::core::ffi::c_uint == 2 as ::core::ffi::c_uint {
        att_error(
            *p.offset(0 as ::core::ffi::c_int as isize),
            s,
            ATT_ERR_NOT_FOUND as ::core::ffi::c_int as uint8_t,
        );
    } else {
        att_send(k);
    };
}
unsafe extern "C" fn att_find_by_type(mut p: *const uint8_t, mut n: uint16_t) {
    let mut s: uint16_t = 0;
    let mut e: uint16_t = 0;
    let mut h: uint16_t = 0;
    let mut k: uint16_t = 1 as uint16_t;
    let mut type_0: uint16_t = ble_rd16(p.offset(5 as ::core::ffi::c_int as isize));
    if att_range(p, &raw mut s, &raw mut e) == 0 {
        return;
    }
    batt.buf[0 as ::core::ffi::c_int as usize] = 0x7 as uint8_t;
    h = s;
    while h as ::core::ffi::c_int <= e as ::core::ffi::c_int
        && h as ::core::ffi::c_int <= H_LAST as ::core::ffi::c_int
        && (k as ::core::ffi::c_uint).wrapping_add(4 as ::core::ffi::c_uint)
            <= batt.mtu as ::core::ffi::c_uint
    {
        let mut v: *const uint8_t = ::core::ptr::null::<uint8_t>();
        let mut vl: uint8_t = 0;
        if !(ATT_DB[h as usize].flags as ::core::ffi::c_int & A_128 as ::core::ffi::c_int != 0
            || ATT_DB[h as usize].type_0 as ::core::ffi::c_int != type_0 as ::core::ffi::c_int)
        {
            vl = att_len(h, &raw mut v);
            if !(vl as ::core::ffi::c_uint
                != (n as ::core::ffi::c_uint).wrapping_sub(7 as ::core::ffi::c_uint)
                || ble_eq(
                    v,
                    p.offset(7 as ::core::ffi::c_int as isize),
                    vl as uint32_t,
                ) == 0)
            {
                ble_wr16(
                    (&raw mut batt.buf as *mut uint8_t).offset(k as ::core::ffi::c_int as isize),
                    h as uint32_t,
                );
                ble_wr16(
                    (&raw mut batt.buf as *mut uint8_t)
                        .offset(k as ::core::ffi::c_int as isize)
                        .offset(2 as ::core::ffi::c_uint as isize),
                    (if ATT_DB[h as usize].flags as ::core::ffi::c_int & A_SVC as ::core::ffi::c_int
                        != 0
                    {
                        att_group_end(h) as ::core::ffi::c_int
                    } else {
                        h as ::core::ffi::c_int
                    }) as uint32_t,
                );
                k = (k as ::core::ffi::c_uint).wrapping_add(4 as ::core::ffi::c_uint) as uint16_t;
            }
        }
        h = h.wrapping_add(1);
    }
    if k as ::core::ffi::c_uint == 1 as ::core::ffi::c_uint {
        att_error(
            *p.offset(0 as ::core::ffi::c_int as isize),
            s,
            ATT_ERR_NOT_FOUND as ::core::ffi::c_int as uint8_t,
        );
    } else {
        att_send(k);
    };
}
unsafe extern "C" fn att_read_by(mut p: *const uint8_t, mut n: uint16_t) {
    let mut s: uint16_t = 0;
    let mut e: uint16_t = 0;
    let mut h: uint16_t = 0;
    let mut k: uint16_t = 2 as uint16_t;
    let mut grp: uint16_t = (*p.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
        == 0x10 as ::core::ffi::c_uint) as ::core::ffi::c_int
        as uint16_t;
    let mut ul: uint16_t =
        (n as ::core::ffi::c_uint).wrapping_sub(5 as ::core::ffi::c_uint) as uint16_t;
    let mut t: uint16_t = 0;
    if ul as ::core::ffi::c_uint != 2 as ::core::ffi::c_uint
        && ul as ::core::ffi::c_uint != 16 as ::core::ffi::c_uint
    {
        att_error(
            *p.offset(0 as ::core::ffi::c_int as isize),
            0 as uint16_t,
            ATT_ERR_PDU as ::core::ffi::c_int as uint8_t,
        );
        return;
    }
    if att_range(p, &raw mut s, &raw mut e) == 0 {
        return;
    }
    t = att_uuid16(p.offset(5 as ::core::ffi::c_int as isize), ul);
    if grp as ::core::ffi::c_int != 0
        && t as ::core::ffi::c_uint != 0x2800 as ::core::ffi::c_uint
        && t as ::core::ffi::c_uint != 0x2801 as ::core::ffi::c_uint
    {
        att_error(
            *p.offset(0 as ::core::ffi::c_int as isize),
            s,
            ATT_ERR_GROUP as ::core::ffi::c_int as uint8_t,
        );
        return;
    }
    batt.buf[0 as ::core::ffi::c_int as usize] =
        (*p.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint)
            .wrapping_add(1 as ::core::ffi::c_uint) as uint8_t;
    h = s;
    while h as ::core::ffi::c_int <= e as ::core::ffi::c_int
        && h as ::core::ffi::c_int <= H_LAST as ::core::ffi::c_int
    {
        let mut v: *const uint8_t = ::core::ptr::null::<uint8_t>();
        let mut vl: uint32_t = 0;
        let mut el: uint32_t = 0;
        if !(att_type_is(h, p.offset(5 as ::core::ffi::c_int as isize), ul) == 0) {
            if ATT_DB[h as usize].flags as ::core::ffi::c_int & A_R as ::core::ffi::c_int == 0 {
                if !(k as ::core::ffi::c_uint == 2 as ::core::ffi::c_uint) {
                    break;
                }
                att_error(
                    *p.offset(0 as ::core::ffi::c_int as isize),
                    h,
                    ATT_ERR_READ as ::core::ffi::c_int as uint8_t,
                );
                return;
            } else {
                vl = ble_min(
                    att_len(h, &raw mut v) as uint32_t,
                    (batt.mtu as uint32_t)
                        .wrapping_sub(2 as uint32_t)
                        .wrapping_sub(
                            (if grp as ::core::ffi::c_int != 0 {
                                4 as uint32_t
                            } else {
                                2 as uint32_t
                            }),
                        ),
                );
                vl = ble_min(vl, 251 as uint32_t);
                el = (if grp as ::core::ffi::c_int != 0 {
                    4 as uint32_t
                } else {
                    2 as uint32_t
                })
                .wrapping_add(vl);
                if k as ::core::ffi::c_uint == 2 as ::core::ffi::c_uint {
                    batt.buf[1 as ::core::ffi::c_int as usize] = el as uint8_t;
                } else if batt.buf[1 as ::core::ffi::c_int as usize] as uint32_t != el
                    || (k as uint32_t).wrapping_add(el) > batt.mtu as uint32_t
                {
                    break;
                }
                ble_wr16(
                    (&raw mut batt.buf as *mut uint8_t).offset(k as ::core::ffi::c_int as isize),
                    h as uint32_t,
                );
                if grp != 0 {
                    ble_wr16(
                        (&raw mut batt.buf as *mut uint8_t)
                            .offset(k as ::core::ffi::c_int as isize)
                            .offset(2 as ::core::ffi::c_uint as isize),
                        att_group_end(h) as uint32_t,
                    );
                }
                ble_cpy(
                    (&raw mut batt.buf as *mut uint8_t)
                        .offset(k as ::core::ffi::c_int as isize)
                        .offset(el as isize)
                        .offset(-(vl as isize)),
                    v,
                    vl,
                );
                k = (k as uint32_t).wrapping_add(el) as uint16_t;
            }
        }
        h = h.wrapping_add(1);
    }
    if k as ::core::ffi::c_uint == 2 as ::core::ffi::c_uint {
        att_error(
            *p.offset(0 as ::core::ffi::c_int as isize),
            s,
            ATT_ERR_NOT_FOUND as ::core::ffi::c_int as uint8_t,
        );
    } else {
        att_send(k);
    };
}
unsafe extern "C" fn att_read(mut p: *const uint8_t, mut n: uint16_t) {
    let mut h: uint16_t = ble_rd16(p.offset(1 as ::core::ffi::c_int as isize));
    let mut off: uint16_t = (if *p.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
        == 0xc as ::core::ffi::c_uint
    {
        ble_rd16(p.offset(3 as ::core::ffi::c_int as isize)) as ::core::ffi::c_uint
    } else {
        0 as ::core::ffi::c_uint
    }) as uint16_t;
    let mut v: *const uint8_t = ::core::ptr::null::<uint8_t>();
    let mut vl: uint32_t = 0;
    if (n as ::core::ffi::c_uint)
        < (if *p.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
            == 0xc as ::core::ffi::c_uint
        {
            5 as ::core::ffi::c_uint
        } else {
            3 as ::core::ffi::c_uint
        })
    {
        att_error(
            *p.offset(0 as ::core::ffi::c_int as isize),
            0 as uint16_t,
            ATT_ERR_PDU as ::core::ffi::c_int as uint8_t,
        );
        return;
    }
    if h == 0 || h as ::core::ffi::c_int > H_LAST as ::core::ffi::c_int {
        att_error(
            *p.offset(0 as ::core::ffi::c_int as isize),
            h,
            ATT_ERR_HANDLE as ::core::ffi::c_int as uint8_t,
        );
        return;
    }
    if ATT_DB[h as usize].flags as ::core::ffi::c_int & A_R as ::core::ffi::c_int == 0 {
        att_error(
            *p.offset(0 as ::core::ffi::c_int as isize),
            h,
            ATT_ERR_READ as ::core::ffi::c_int as uint8_t,
        );
        return;
    }
    if att_need_enc(h) != 0 {
        att_error(
            *p.offset(0 as ::core::ffi::c_int as isize),
            h,
            ATT_ERR_AUTHEN as ::core::ffi::c_int as uint8_t,
        );
        return;
    }
    vl = att_len(h, &raw mut v) as uint32_t;
    if off as uint32_t > vl {
        att_error(
            *p.offset(0 as ::core::ffi::c_int as isize),
            h,
            ATT_ERR_OFFSET as ::core::ffi::c_int as uint8_t,
        );
        return;
    }
    vl = ble_min(
        vl.wrapping_sub(off as uint32_t),
        (batt.mtu as uint32_t).wrapping_sub(1 as uint32_t),
    );
    batt.buf[0 as ::core::ffi::c_int as usize] =
        (*p.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint)
            .wrapping_add(1 as ::core::ffi::c_uint) as uint8_t;
    if vl != 0 {
        ble_cpy(
            (&raw mut batt.buf as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize),
            v.offset(off as ::core::ffi::c_int as isize),
            vl,
        );
    }
    att_send((1 as uint32_t).wrapping_add(vl) as uint16_t);
}
unsafe extern "C" fn att_midi_in(
    mut ctx: *mut ::core::ffi::c_void,
    mut pkt: uint32_t,
    mut ts: uint16_t,
) {
    ble_app_midi_in(pkt, ts, *(ctx as *const uint16_t));
}
unsafe extern "C" fn ble_att_midi_packet(mut v: *const uint8_t, mut n: uint16_t) {
    let mut last: uint16_t = ble_midi_last_ts(v, n);
    ble_midi_dec(
        &raw mut batt.dec,
        v,
        n,
        Some(
            att_midi_in as unsafe extern "C" fn(*mut ::core::ffi::c_void, uint32_t, uint16_t) -> (),
        ),
        &raw mut last as *mut ::core::ffi::c_void,
    );
}
unsafe extern "C" fn att_write(mut h: uint16_t, mut v: *const uint8_t, mut n: uint16_t) -> uint8_t {
    if h == 0 || h as ::core::ffi::c_int > H_LAST as ::core::ffi::c_int {
        return ATT_ERR_HANDLE as ::core::ffi::c_int as uint8_t;
    }
    if ATT_DB[h as usize].flags as ::core::ffi::c_int & A_W as ::core::ffi::c_int == 0 {
        return ATT_ERR_WRITE as ::core::ffi::c_int as uint8_t;
    }
    if att_need_enc(h) != 0 {
        return ATT_ERR_AUTHEN as ::core::ffi::c_int as uint8_t;
    }
    if h as ::core::ffi::c_int == H_MIDI_IO as ::core::ffi::c_int {
        ble_att_midi_packet(v, n);
        return 0 as uint8_t;
    }
    if n as ::core::ffi::c_uint != 2 as ::core::ffi::c_uint {
        return ATT_ERR_VAL_LEN as ::core::ffi::c_int as uint8_t;
    }
    if h as ::core::ffi::c_int == H_SC_CCC as ::core::ffi::c_int {
        batt.ccc_sc = (*v.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
            & 2 as ::core::ffi::c_uint) as uint8_t;
        batt.sc_due = (0 as ::core::ffi::c_int != 0 && batt.ccc_sc as ::core::ffi::c_int != 0)
            as ::core::ffi::c_int as uint8_t;
    } else {
        let mut was: uint8_t = batt.ccc_midi;
        batt.ccc_midi = (*v.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
            & 1 as ::core::ffi::c_uint) as uint8_t;
        if batt.ccc_midi as ::core::ffi::c_int != was as ::core::ffi::c_int {
            if batt.ccc_midi != 0 {
                ble_midi_enc_reset(&raw mut batt.enc);
                ble_sig_want_fast();
            }
            ble_app_state();
        }
    }
    return 0 as uint8_t;
}
unsafe extern "C" fn ble_att_rx(mut p: *const uint8_t, mut n: uint16_t) {
    let mut op: uint8_t = 0;
    let mut err: uint8_t = 0;
    if n == 0 {
        return;
    }
    op = *p.offset(0 as ::core::ffi::c_int as isize);
    if ble_ll_central() != 0 && ble_gattc_rx(p, n) != 0 {
        return;
    }
    match op as ::core::ffi::c_int {
        2 => {
            if !(n as ::core::ffi::c_uint != 3 as ::core::ffi::c_uint) {
                batt.mtu = ble_min(
                    if (ble_rd16(p.offset(1 as ::core::ffi::c_int as isize)) as ::core::ffi::c_uint)
                        < 23 as ::core::ffi::c_uint
                    {
                        23 as uint32_t
                    } else {
                        ble_rd16(p.offset(1 as ::core::ffi::c_int as isize)) as uint32_t
                    },
                    247 as uint32_t,
                ) as uint16_t;
                batt.buf[0 as ::core::ffi::c_int as usize] = 0x3 as uint8_t;
                ble_wr16(
                    (&raw mut batt.buf as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize),
                    247 as uint32_t,
                );
                att_send(3 as uint16_t);
                return;
            }
        }
        4 => {
            if !(n as ::core::ffi::c_uint != 5 as ::core::ffi::c_uint) {
                att_find_info(p);
                return;
            }
        }
        6 => {
            if !((n as ::core::ffi::c_uint) < 7 as ::core::ffi::c_uint) {
                att_find_by_type(p, n);
                return;
            }
        }
        8 | 16 => {
            if !((n as ::core::ffi::c_uint) < 7 as ::core::ffi::c_uint) {
                att_read_by(p, n);
                return;
            }
        }
        10 | 12 => {
            att_read(p, n);
            return;
        }
        18 | 82 => {
            if !((n as ::core::ffi::c_uint) < 3 as ::core::ffi::c_uint) {
                if !(ble_rd16(p.offset(1 as ::core::ffi::c_int as isize)) as ::core::ffi::c_int
                    != H_MIDI_IO as ::core::ffi::c_int)
                {
                    op as ::core::ffi::c_int == 0x52 as ::core::ffi::c_int;
                }
                err = att_write(
                    ble_rd16(p.offset(1 as ::core::ffi::c_int as isize)),
                    p.offset(3 as ::core::ffi::c_int as isize),
                    (n as ::core::ffi::c_uint).wrapping_sub(3 as ::core::ffi::c_uint) as uint16_t,
                );
                if op as ::core::ffi::c_int == 0x52 as ::core::ffi::c_int {
                    return;
                }
                if err != 0 {
                    att_error(
                        op,
                        ble_rd16(p.offset(1 as ::core::ffi::c_int as isize)),
                        err,
                    );
                } else {
                    batt.buf[0 as ::core::ffi::c_int as usize] = 0x13 as uint8_t;
                    att_send(1 as uint16_t);
                }
                return;
            }
        }
        30 => {
            batt.ind_wait = 0 as uint8_t;
            return;
        }
        _ => {
            if op as ::core::ffi::c_uint & 0x40 as ::core::ffi::c_uint == 0
                && op as ::core::ffi::c_uint & 1 as ::core::ffi::c_uint == 0 as ::core::ffi::c_uint
                && op as ::core::ffi::c_uint != 0x1e as ::core::ffi::c_uint
            {
                att_error(
                    op,
                    0 as uint16_t,
                    ATT_ERR_NOT_SUPP as ::core::ffi::c_int as uint8_t,
                );
            }
            return;
        }
    }
    att_error(
        op,
        0 as uint16_t,
        ATT_ERR_PDU as ::core::ffi::c_int as uint8_t,
    );
}
unsafe extern "C" fn att_midi_out() {
    let mut pkt: uint32_t = 0;
    let mut t: uint32_t = 0;
    let mut k: uint32_t = 0;
    let mut h: uint16_t = H_MIDI_IO as ::core::ffi::c_int as uint16_t;
    let mut op: uint8_t = 0x1b as uint8_t;
    let mut on: uint8_t =
        (batt.ccc_midi as ::core::ffi::c_uint & 1 as ::core::ffi::c_uint) as uint8_t;
    if ble_ll_central() != 0 {
        h = ble_gattc_midi();
        op = 0x52 as uint8_t;
        on = (h as ::core::ffi::c_int != 0 as ::core::ffi::c_int) as ::core::ffi::c_int as uint8_t;
    }
    if on == 0 {
        while ble_app_midi_peek(&raw mut pkt, &raw mut t) != 0 {
            ble_app_midi_pop();
        }
        return;
    }
    k = 0 as uint32_t;
    while k < 2 as uint32_t {
        let mut len: uint16_t = 0;
        if ble_app_midi_peek(&raw mut pkt, &raw mut t) == 0
            || ble_ll_tx_room()
                < (batt.mtu as uint32_t).wrapping_add((247 as uint32_t).wrapping_add(8 as uint32_t))
        {
            return;
        }
        ble_midi_enc_begin(
            &raw mut batt.enc,
            (&raw mut batt.buf as *mut uint8_t).offset(3 as ::core::ffi::c_int as isize),
            (batt.mtu as ::core::ffi::c_uint).wrapping_sub(3 as ::core::ffi::c_uint) as uint16_t,
        );
        while ble_app_midi_peek(&raw mut pkt, &raw mut t) != 0 {
            let mut r: ::core::ffi::c_int = ble_midi_enc_add(&raw mut batt.enc, pkt, t);
            if r == 0 {
                break;
            }
            ble_app_midi_pop();
        }
        len = ble_midi_enc_len(&raw mut batt.enc);
        if len == 0 {
            return;
        }
        batt.buf[0 as ::core::ffi::c_int as usize] = op;
        ble_wr16(
            (&raw mut batt.buf as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize),
            h as uint32_t,
        );
        att_send((3 as ::core::ffi::c_uint).wrapping_add(len as ::core::ffi::c_uint) as uint16_t);
        k = k.wrapping_add(1);
    }
}
unsafe extern "C" fn ble_att_event() {
    if batt.sc_due as ::core::ffi::c_int != 0
        && batt.ind_wait == 0
        && ble_ll_tx_room()
            >= (7 as uint32_t).wrapping_add((247 as uint32_t).wrapping_add(8 as uint32_t))
    {
        batt.buf[0 as ::core::ffi::c_int as usize] = 0x1d as uint8_t;
        ble_wr16(
            (&raw mut batt.buf as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize),
            H_SC as ::core::ffi::c_int as uint32_t,
        );
        ble_cpy(
            (&raw mut batt.buf as *mut uint8_t).offset(3 as ::core::ffi::c_int as isize),
            &raw const V_SC as *const uint8_t,
            4 as uint32_t,
        );
        att_send(7 as uint16_t);
        batt.sc_due = 0 as uint8_t;
        batt.ind_wait = 1 as uint8_t;
    }
    att_midi_out();
}
static mut GC_UUID_MIDI_IO: [uint8_t; 16] = [
    0xf3 as ::core::ffi::c_int as uint8_t,
    0x6b as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x9d as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0xf2 as ::core::ffi::c_int as uint8_t,
    0xa9 as ::core::ffi::c_int as uint8_t,
    0xa1 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0x41 as ::core::ffi::c_int as uint8_t,
    0x68 as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0xdb as ::core::ffi::c_int as uint8_t,
    0xe5 as ::core::ffi::c_int as uint8_t,
    0x72 as ::core::ffi::c_int as uint8_t,
    0x77 as ::core::ffi::c_int as uint8_t,
];
static mut bgc: C2RustUnnamed_11 = C2RustUnnamed_11 {
    st: 0,
    wait_sec: 0,
    due: 0,
    late_n: 0,
    late_at: 0,
    req: [0; 23],
    req_n: 0,
    t_req: 0,
    svc_s: 0,
    svc_e: 0,
    val: 0,
    end: 0,
    cccd: 0,
    next: 0,
};
unsafe extern "C" fn gc_send() {
    if ble_ll_send(
        L2CAP_CID_ATT as ::core::ffi::c_int as uint16_t,
        &raw mut bgc.req as *mut uint8_t,
        bgc.req_n as uint16_t,
    ) == 0
    {
        bgc.due = 1 as uint8_t;
        return;
    }
    bgc.due = 0 as uint8_t;
    bgc.t_req = ble_hw_time_us();
}
unsafe extern "C" fn gc_req_range(
    mut op: uint8_t,
    mut s: uint16_t,
    mut e: uint16_t,
    mut type_0: uint16_t,
) {
    bgc.req[0 as ::core::ffi::c_int as usize] = op;
    ble_wr16(
        (&raw mut bgc.req as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize),
        s as uint32_t,
    );
    ble_wr16(
        (&raw mut bgc.req as *mut uint8_t).offset(3 as ::core::ffi::c_int as isize),
        e as uint32_t,
    );
    bgc.req_n = 5 as uint8_t;
    if type_0 != 0 {
        ble_wr16(
            (&raw mut bgc.req as *mut uint8_t).offset(5 as ::core::ffi::c_int as isize),
            type_0 as uint32_t,
        );
        bgc.req_n = 7 as uint8_t;
    }
    gc_send();
}
unsafe extern "C" fn gc_fail(mut why: uint8_t, mut code: uint8_t) {
    bgc.st = G_FAIL as ::core::ffi::c_int as uint8_t;
    ble_central_gattc_fail(why, code);
}
unsafe extern "C" fn gc_step(mut st: uint8_t) {
    bgc.st = st;
}
unsafe extern "C" fn gc_find_service() {
    gc_step(G_SVC as ::core::ffi::c_int as uint8_t);
    bgc.req[0 as ::core::ffi::c_int as usize] = 0x6 as uint8_t;
    ble_wr16(
        (&raw mut bgc.req as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize),
        1 as uint32_t,
    );
    ble_wr16(
        (&raw mut bgc.req as *mut uint8_t).offset(3 as ::core::ffi::c_int as isize),
        0xffff as uint32_t,
    );
    ble_wr16(
        (&raw mut bgc.req as *mut uint8_t).offset(5 as ::core::ffi::c_int as isize),
        0x2800 as uint32_t,
    );
    ble_cpy(
        (&raw mut bgc.req as *mut uint8_t).offset(7 as ::core::ffi::c_int as isize),
        &raw const BLE_UUID_MIDI_SVC as *const uint8_t,
        16 as uint32_t,
    );
    bgc.req_n = 23 as uint8_t;
    gc_send();
}
unsafe extern "C" fn gc_chars(mut from: uint16_t) {
    gc_step(G_CHR as ::core::ffi::c_int as uint8_t);
    gc_req_range(0x8 as uint8_t, from, bgc.svc_e, 0x2803 as uint16_t);
}
unsafe extern "C" fn gc_descs(mut from: uint16_t) {
    if from as ::core::ffi::c_int > bgc.end as ::core::ffi::c_int {
        gc_fail(
            BLE_CF_NO_MIDI as ::core::ffi::c_int as uint8_t,
            0 as uint8_t,
        );
        return;
    }
    gc_step(G_DSC as ::core::ffi::c_int as uint8_t);
    gc_req_range(0x4 as uint8_t, from, bgc.end, 0 as uint16_t);
}
unsafe extern "C" fn gc_subscribe() {
    gc_step(G_CCCD as ::core::ffi::c_int as uint8_t);
    bgc.req[0 as ::core::ffi::c_int as usize] = 0x12 as uint8_t;
    ble_wr16(
        (&raw mut bgc.req as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize),
        bgc.cccd as uint32_t,
    );
    bgc.req[3 as ::core::ffi::c_int as usize] = 0x1 as uint8_t;
    bgc.req[4 as ::core::ffi::c_int as usize] = 0 as uint8_t;
    bgc.req_n = 5 as uint8_t;
    gc_send();
}
unsafe extern "C" fn gc_service(mut s: uint16_t, mut e: uint16_t) {
    bgc.svc_s = s;
    bgc.svc_e = e;
    bgc.val = 0 as uint16_t;
    gc_chars(s);
}
unsafe extern "C" fn gc_chars_rsp(mut p: *const uint8_t, mut n: uint16_t) {
    let mut i: uint16_t = 0;
    let mut el: uint16_t = *p.offset(1 as ::core::ffi::c_int as isize) as uint16_t;
    let mut last: uint16_t = 0 as uint16_t;
    if (el as ::core::ffi::c_uint) < 7 as ::core::ffi::c_uint {
        return;
    }
    i = 2 as uint16_t;
    while i as ::core::ffi::c_int + el as ::core::ffi::c_int <= n as ::core::ffi::c_int {
        let mut decl: uint16_t = ble_rd16(p.offset(i as ::core::ffi::c_int as isize));
        let mut v: uint16_t = ble_rd16(
            p.offset(i as ::core::ffi::c_int as isize)
                .offset(3 as ::core::ffi::c_int as isize),
        );
        last = decl;
        if bgc.val as ::core::ffi::c_int != 0
            && decl as ::core::ffi::c_int > bgc.val as ::core::ffi::c_int
        {
            bgc.end =
                (decl as ::core::ffi::c_uint).wrapping_sub(1 as ::core::ffi::c_uint) as uint16_t;
            gc_descs(
                (bgc.val as ::core::ffi::c_uint).wrapping_add(1 as ::core::ffi::c_uint) as uint16_t,
            );
            return;
        }
        if bgc.val == 0
            && el as ::core::ffi::c_uint == 21 as ::core::ffi::c_uint
            && ble_eq(
                p.offset(i as ::core::ffi::c_int as isize)
                    .offset(5 as ::core::ffi::c_int as isize),
                &raw const GC_UUID_MIDI_IO as *const uint8_t,
                16 as uint32_t,
            ) != 0
            && *p.offset((i as ::core::ffi::c_int + 2 as ::core::ffi::c_int) as isize)
                as ::core::ffi::c_uint
                & 0x10 as ::core::ffi::c_uint
                != 0
        {
            bgc.val = v;
        }
        i = (i as ::core::ffi::c_int + el as ::core::ffi::c_int) as uint16_t;
    }
    if last as ::core::ffi::c_int >= bgc.svc_e as ::core::ffi::c_int || last == 0 {
        if bgc.val == 0 {
            gc_fail(
                BLE_CF_NO_MIDI as ::core::ffi::c_int as uint8_t,
                0 as uint8_t,
            );
            return;
        }
        bgc.end = bgc.svc_e;
        gc_descs(
            (bgc.val as ::core::ffi::c_uint).wrapping_add(1 as ::core::ffi::c_uint) as uint16_t,
        );
        return;
    }
    gc_chars((last as ::core::ffi::c_uint).wrapping_add(1 as ::core::ffi::c_uint) as uint16_t);
}
unsafe extern "C" fn gc_descs_rsp(mut p: *const uint8_t, mut n: uint16_t) {
    let mut i: uint16_t = 0;
    let mut el: uint16_t = (if *p.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
        == 1 as ::core::ffi::c_uint
    {
        4 as ::core::ffi::c_uint
    } else {
        18 as ::core::ffi::c_uint
    }) as uint16_t;
    let mut last: uint16_t = 0 as uint16_t;
    i = 2 as uint16_t;
    while i as ::core::ffi::c_int + el as ::core::ffi::c_int <= n as ::core::ffi::c_int {
        last = ble_rd16(p.offset(i as ::core::ffi::c_int as isize));
        if el as ::core::ffi::c_uint == 4 as ::core::ffi::c_uint
            && ble_rd16(
                p.offset(i as ::core::ffi::c_int as isize)
                    .offset(2 as ::core::ffi::c_int as isize),
            ) as ::core::ffi::c_uint
                == 0x2902 as ::core::ffi::c_uint
        {
            bgc.cccd = last;
            gc_subscribe();
            return;
        }
        i = (i as ::core::ffi::c_int + el as ::core::ffi::c_int) as uint16_t;
    }
    gc_descs((last as ::core::ffi::c_uint).wrapping_add(1 as ::core::ffi::c_uint) as uint16_t);
}
unsafe extern "C" fn gc_groups_rsp(mut p: *const uint8_t, mut n: uint16_t) {
    let mut i: uint16_t = 0;
    let mut el: uint16_t = *p.offset(1 as ::core::ffi::c_int as isize) as uint16_t;
    let mut last: uint16_t = 0 as uint16_t;
    if (el as ::core::ffi::c_uint) < 6 as ::core::ffi::c_uint {
        gc_fail(BLE_CF_GATT as ::core::ffi::c_int as uint8_t, 0 as uint8_t);
        return;
    }
    i = 2 as uint16_t;
    while i as ::core::ffi::c_int + el as ::core::ffi::c_int <= n as ::core::ffi::c_int {
        last = ble_rd16(
            p.offset(i as ::core::ffi::c_int as isize)
                .offset(2 as ::core::ffi::c_int as isize),
        );
        if el as ::core::ffi::c_uint == 20 as ::core::ffi::c_uint
            && ble_eq(
                p.offset(i as ::core::ffi::c_int as isize)
                    .offset(4 as ::core::ffi::c_int as isize),
                &raw const BLE_UUID_MIDI_SVC as *const uint8_t,
                16 as uint32_t,
            ) != 0
        {
            gc_service(ble_rd16(p.offset(i as ::core::ffi::c_int as isize)), last);
            return;
        }
        i = (i as ::core::ffi::c_int + el as ::core::ffi::c_int) as uint16_t;
    }
    if last == 0 || last as ::core::ffi::c_uint == 0xffff as ::core::ffi::c_uint {
        gc_fail(
            BLE_CF_NO_MIDI as ::core::ffi::c_int as uint8_t,
            0 as uint8_t,
        );
        return;
    }
    gc_req_range(
        0x10 as uint8_t,
        (last as ::core::ffi::c_uint).wrapping_add(1 as ::core::ffi::c_uint) as uint16_t,
        0xffff as uint16_t,
        0x2800 as uint16_t,
    );
}
unsafe extern "C" fn gc_error(mut p: *const uint8_t) {
    let mut code: uint8_t = *p.offset(4 as ::core::ffi::c_int as isize);
    if code as ::core::ffi::c_int == GE_AUTHEN as ::core::ffi::c_int
        || code as ::core::ffi::c_int == GE_ENC as ::core::ffi::c_int
        || code as ::core::ffi::c_int == GE_KEY_SIZE as ::core::ffi::c_int
    {
        if ble_central_gattc_auth(code) != 0 {
            bgc.wait_sec = 1 as uint8_t;
        } else if code as ::core::ffi::c_int == GE_ENC as ::core::ffi::c_int
            && ble_ll_encrypted() != 0
            && (bgc.late_n as ::core::ffi::c_uint) < 5 as ::core::ffi::c_uint
        {
            bgc.late_n = bgc.late_n.wrapping_add(1);
            bgc.late_at = ble_hw_time_us().wrapping_add(700000 as uint32_t);
            if bgc.late_at == 0 {
                bgc.late_at = 1 as uint32_t;
            }
        } else {
            gc_fail(BLE_CF_AUTH as ::core::ffi::c_int as uint8_t, code);
        }
        return;
    }
    match bgc.st as ::core::ffi::c_int {
        2 => {
            if code as ::core::ffi::c_int == GE_NOT_SUPP as ::core::ffi::c_int {
                gc_step(G_SVC_GRP as ::core::ffi::c_int as uint8_t);
                gc_req_range(
                    0x10 as uint8_t,
                    1 as uint16_t,
                    0xffff as uint16_t,
                    0x2800 as uint16_t,
                );
            } else {
                gc_fail(
                    (if code as ::core::ffi::c_int == GE_NOT_FOUND as ::core::ffi::c_int {
                        BLE_CF_NO_MIDI as ::core::ffi::c_int
                    } else {
                        BLE_CF_GATT as ::core::ffi::c_int
                    }) as uint8_t,
                    code,
                );
            }
            return;
        }
        3 => {
            gc_fail(
                (if code as ::core::ffi::c_int == GE_NOT_FOUND as ::core::ffi::c_int {
                    BLE_CF_NO_MIDI as ::core::ffi::c_int
                } else {
                    BLE_CF_GATT as ::core::ffi::c_int
                }) as uint8_t,
                code,
            );
            return;
        }
        4 => {
            if code as ::core::ffi::c_int == GE_NOT_FOUND as ::core::ffi::c_int
                && bgc.val as ::core::ffi::c_int != 0
            {
                bgc.end = bgc.svc_e;
                gc_descs(
                    (bgc.val as ::core::ffi::c_uint).wrapping_add(1 as ::core::ffi::c_uint)
                        as uint16_t,
                );
            } else {
                gc_fail(
                    (if code as ::core::ffi::c_int == GE_NOT_FOUND as ::core::ffi::c_int {
                        BLE_CF_NO_MIDI as ::core::ffi::c_int
                    } else {
                        BLE_CF_GATT as ::core::ffi::c_int
                    }) as uint8_t,
                    code,
                );
            }
            return;
        }
        5 => {
            gc_fail(
                (if code as ::core::ffi::c_int == GE_NOT_FOUND as ::core::ffi::c_int {
                    BLE_CF_NO_MIDI as ::core::ffi::c_int
                } else {
                    BLE_CF_GATT as ::core::ffi::c_int
                }) as uint8_t,
                code,
            );
            return;
        }
        _ => {
            gc_fail(BLE_CF_GATT as ::core::ffi::c_int as uint8_t, code);
            return;
        }
    };
}
unsafe extern "C" fn ble_gattc_reset() {
    ble_zero(
        &raw mut bgc as *mut uint8_t,
        ::core::mem::size_of::<C2RustUnnamed_11>() as uint32_t,
    );
}
unsafe extern "C" fn ble_gattc_start() {
    ble_gattc_reset();
    gc_step(G_MTU as ::core::ffi::c_int as uint8_t);
    bgc.req[0 as ::core::ffi::c_int as usize] = 0x2 as uint8_t;
    ble_wr16(
        (&raw mut bgc.req as *mut uint8_t).offset(1 as ::core::ffi::c_int as isize),
        247 as uint32_t,
    );
    bgc.req_n = 3 as uint8_t;
    gc_send();
}
unsafe extern "C" fn ble_gattc_retry() {
    if bgc.wait_sec == 0 {
        return;
    }
    bgc.wait_sec = 0 as uint8_t;
    gc_send();
}
unsafe extern "C" fn ble_gattc_midi() -> uint16_t {
    return (if bgc.st as ::core::ffi::c_int == G_READY as ::core::ffi::c_int {
        bgc.val as ::core::ffi::c_uint
    } else {
        0 as ::core::ffi::c_uint
    }) as uint16_t;
}
unsafe extern "C" fn ble_gattc_rx(mut p: *const uint8_t, mut n: uint16_t) -> ::core::ffi::c_int {
    let mut op: uint8_t = *p.offset(0 as ::core::ffi::c_int as isize);
    if op as ::core::ffi::c_uint == 0x1b as ::core::ffi::c_uint
        || op as ::core::ffi::c_uint == 0x1d as ::core::ffi::c_uint
    {
        if op as ::core::ffi::c_uint == 0x1d as ::core::ffi::c_uint {
            static mut conf: uint8_t = 0x1e as uint8_t;
            ble_ll_send(
                L2CAP_CID_ATT as ::core::ffi::c_int as uint16_t,
                &raw const conf,
                1 as uint16_t,
            );
        }
        if n as ::core::ffi::c_uint >= 3 as ::core::ffi::c_uint
            && bgc.st as ::core::ffi::c_int == G_READY as ::core::ffi::c_int
            && ble_rd16(p.offset(1 as ::core::ffi::c_int as isize)) as ::core::ffi::c_int
                == bgc.val as ::core::ffi::c_int
        {
            ble_att_midi_packet(
                p.offset(3 as ::core::ffi::c_int as isize),
                (n as ::core::ffi::c_uint).wrapping_sub(3 as ::core::ffi::c_uint) as uint16_t,
            );
        }
        return 1 as ::core::ffi::c_int;
    }
    if op as ::core::ffi::c_uint != 0x1 as ::core::ffi::c_uint
        && (op as ::core::ffi::c_uint & 1 as ::core::ffi::c_uint == 0
            || op as ::core::ffi::c_uint > 0x19 as ::core::ffi::c_uint)
    {
        return 0 as ::core::ffi::c_int;
    }
    if bgc.st as ::core::ffi::c_int == G_IDLE as ::core::ffi::c_int
        || bgc.st as ::core::ffi::c_int == G_READY as ::core::ffi::c_int
        || bgc.st as ::core::ffi::c_int == G_FAIL as ::core::ffi::c_int
        || bgc.wait_sec as ::core::ffi::c_int != 0
        || bgc.late_at != 0
    {
        return 1 as ::core::ffi::c_int;
    }
    if op as ::core::ffi::c_uint == 0x1 as ::core::ffi::c_uint {
        if n as ::core::ffi::c_uint == 5 as ::core::ffi::c_uint
            && *p.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
                == bgc.req[0 as ::core::ffi::c_int as usize] as ::core::ffi::c_int
        {
            bgc.t_req = 0 as uint32_t;
            gc_error(p);
        }
        return 1 as ::core::ffi::c_int;
    }
    if op as ::core::ffi::c_int
        != (bgc.req[0 as ::core::ffi::c_int as usize] as ::core::ffi::c_uint)
            .wrapping_add(1 as ::core::ffi::c_uint) as uint8_t as ::core::ffi::c_int
    {
        return 1 as ::core::ffi::c_int;
    }
    bgc.t_req = 0 as uint32_t;
    match bgc.st as ::core::ffi::c_int {
        1 => {
            if n as ::core::ffi::c_uint == 3 as ::core::ffi::c_uint {
                let mut m: uint16_t = ble_rd16(p.offset(1 as ::core::ffi::c_int as isize));
                ble_att_set_mtu(
                    (if (m as ::core::ffi::c_uint) < 23 as ::core::ffi::c_uint {
                        23 as ::core::ffi::c_uint
                    } else {
                        m as ::core::ffi::c_uint
                    }) as uint16_t,
                );
            }
            gc_find_service();
            return 1 as ::core::ffi::c_int;
        }
        2 => {
            if n as ::core::ffi::c_uint >= 5 as ::core::ffi::c_uint {
                gc_service(
                    ble_rd16(p.offset(1 as ::core::ffi::c_int as isize)),
                    ble_rd16(p.offset(3 as ::core::ffi::c_int as isize)),
                );
            } else {
                gc_fail(BLE_CF_GATT as ::core::ffi::c_int as uint8_t, 0 as uint8_t);
            }
            return 1 as ::core::ffi::c_int;
        }
        3 => {
            if n as ::core::ffi::c_uint >= 2 as ::core::ffi::c_uint {
                gc_groups_rsp(p, n);
            }
            return 1 as ::core::ffi::c_int;
        }
        4 => {
            if n as ::core::ffi::c_uint >= 2 as ::core::ffi::c_uint {
                gc_chars_rsp(p, n);
            }
            return 1 as ::core::ffi::c_int;
        }
        5 => {
            if n as ::core::ffi::c_uint >= 2 as ::core::ffi::c_uint {
                gc_descs_rsp(p, n);
            }
            return 1 as ::core::ffi::c_int;
        }
        6 => {
            gc_step(G_READY as ::core::ffi::c_int as uint8_t);
            ble_central_gattc_ready();
            return 1 as ::core::ffi::c_int;
        }
        _ => return 1 as ::core::ffi::c_int,
    };
}
unsafe extern "C" fn ble_gattc_event(mut now: uint32_t) {
    if bgc.st as ::core::ffi::c_int == G_IDLE as ::core::ffi::c_int
        || bgc.st as ::core::ffi::c_int == G_READY as ::core::ffi::c_int
        || bgc.st as ::core::ffi::c_int == G_FAIL as ::core::ffi::c_int
        || bgc.wait_sec as ::core::ffi::c_int != 0
    {
        return;
    }
    if bgc.late_at != 0 {
        if now.wrapping_sub(bgc.late_at) as int32_t >= 0 as int32_t {
            bgc.late_at = 0 as uint32_t;
            gc_send();
        }
        return;
    }
    if bgc.due != 0 {
        gc_send();
        return;
    }
    if bgc.t_req != 0 && now.wrapping_sub(bgc.t_req) > 30000000 as uint32_t {
        gc_fail(
            BLE_CF_GATT as ::core::ffi::c_int as uint8_t,
            0xff as uint8_t,
        );
    }
}
static mut bcen: C2RustUnnamed_1 = C2RustUnnamed_1 {
    st: 0,
    fail: 0,
    code: 0,
    enc_tried: 0,
    pairing: 0,
    encrypted: 0,
    mitm: 0,
    auth: 0,
    leave: 0,
    repair: 0,
    prompted: 0,
    gatt_after_keys: 0,
    late_due: 0,
    leave_t: 0,
    peer: ble_peer {
        addr: [0; 6],
        addr_rand: 0,
        bonded: 0,
        sec: 0,
        ltk: [0; 16],
        rand: [0; 8],
        ediv: 0,
    },
};
unsafe extern "C" fn ble_central_fail() -> uint8_t {
    return bcen.fail;
}
unsafe extern "C" fn ble_central_code() -> uint8_t {
    return bcen.code;
}
unsafe extern "C" fn ble_central_connect(mut p: *const ble_peer) -> ::core::ffi::c_int {
    if ble_ll_connect(&raw const (*p).addr as *const uint8_t, (*p).addr_rand) == 0 {
        return 0 as ::core::ffi::c_int;
    }
    bcen.prompted = 0 as uint8_t;
    bcen.peer = *p;
    bcen.st = BLE_CS_CONNECTING as ::core::ffi::c_int as uint8_t;
    bcen.fail = BLE_CF_NONE as ::core::ffi::c_int as uint8_t;
    bcen.code = 0 as uint8_t;
    return 1 as ::core::ffi::c_int;
}
unsafe extern "C" fn ble_central_cancel() {
    if ble_ll_initiating() != 0 {
        ble_ll_connect_cancel();
        bcen.st = BLE_CS_IDLE as ::core::ffi::c_int as uint8_t;
    } else if ble_ll_central() != 0 {
        ble_ll_disconnect(BLE_ERR_REMOTE_USER as ::core::ffi::c_int as uint8_t);
    }
}
unsafe extern "C" fn bcen_fail(mut why: uint8_t, mut code: uint8_t) {
    if bcen.fail as ::core::ffi::c_int == BLE_CF_NONE as ::core::ffi::c_int {
        bcen.fail = why;
        bcen.code = code;
    }
    if bcen.leave == 0 {
        bcen.leave = 1 as uint8_t;
        bcen.leave_t = ble_hw_time_us();
    }
}
unsafe extern "C" fn ble_central_connected() {
    if ble_ll_central() == 0 {
        return;
    }
    bcen.st = BLE_CS_SETUP as ::core::ffi::c_int as uint8_t;
    bcen.auth = 0 as uint8_t;
    bcen.leave = bcen.auth;
    bcen.encrypted = bcen.leave;
    bcen.pairing = bcen.encrypted;
    bcen.enc_tried = bcen.pairing;
    bcen.late_due = 0 as uint8_t;
    bcen.gatt_after_keys = bcen.late_due;
    bcen.prompted = bcen.gatt_after_keys;
    bcen.repair = bcen.prompted;
    bcen.mitm = (if bcen.peer.sec as ::core::ffi::c_uint & 2 as ::core::ffi::c_uint != 0 {
        1 as ::core::ffi::c_uint
    } else {
        0 as ::core::ffi::c_uint
    }) as uint8_t;
    ble_gattc_start();
    if bcen.peer.bonded != 0 {
        bcen.enc_tried = 1 as uint8_t;
        ble_ll_start_enc(
            &raw mut bcen.peer.ltk as *mut uint8_t as *const uint8_t,
            &raw mut bcen.peer.rand as *mut uint8_t as *const uint8_t,
            bcen.peer.ediv,
        );
    }
}
unsafe extern "C" fn ble_central_disconnected(mut reason: uint8_t) {
    if bcen.st as ::core::ffi::c_int == BLE_CS_SETUP as ::core::ffi::c_int
        || bcen.st as ::core::ffi::c_int == BLE_CS_READY as ::core::ffi::c_int
    {
        if bcen.fail as ::core::ffi::c_int == BLE_CF_NONE as ::core::ffi::c_int {
            bcen.fail = BLE_CF_LOST as ::core::ffi::c_int as uint8_t;
            bcen.code = reason;
            if bcen.peer.bonded as ::core::ffi::c_int != 0
                && bcen.enc_tried as ::core::ffi::c_int != 0
                && bcen.encrypted == 0
                && bcen.pairing == 0
                && (reason as ::core::ffi::c_int == BLE_ERR_MIC_FAILURE as ::core::ffi::c_int
                    || reason as ::core::ffi::c_int
                        == BLE_ERR_PIN_KEY_MISSING as ::core::ffi::c_int)
            {
                bcen.fail = BLE_CF_KEY as ::core::ffi::c_int as uint8_t;
            }
        }
        bcen.st = BLE_CS_IDLE as ::core::ffi::c_int as uint8_t;
    }
    ble_gattc_reset();
}
unsafe extern "C" fn bcen_pair() {
    bcen.pairing = 1 as uint8_t;
    bcen.prompted = 1 as uint8_t;
    ble_smp_pair(bcen.mitm as ::core::ffi::c_int);
}
unsafe extern "C" fn bcen_secure(mut code: uint8_t) -> ::core::ffi::c_int {
    if fm1_ble_pairing_allowed() == 0 {
        bcen_fail(BLE_CF_NEED_PAIR as ::core::ffi::c_int as uint8_t, code);
        return 0 as ::core::ffi::c_int;
    }
    if bcen.pairing != 0 {
        return 1 as ::core::ffi::c_int;
    }
    if bcen.encrypted != 0 {
        if code as ::core::ffi::c_uint == 0x5 as ::core::ffi::c_uint
            && bcen.auth == 0
            && bcen.mitm == 0
            && bcen.repair == 0
        {
            bcen.mitm = 1 as uint8_t;
            bcen.repair = 1 as uint8_t;
            bcen_pair();
            return 1 as ::core::ffi::c_int;
        }
        return 0 as ::core::ffi::c_int;
    }
    if bcen.peer.bonded != 0 {
        if bcen.enc_tried == 0 {
            bcen.enc_tried = 1 as uint8_t;
            ble_ll_start_enc(
                &raw mut bcen.peer.ltk as *mut uint8_t as *const uint8_t,
                &raw mut bcen.peer.rand as *mut uint8_t as *const uint8_t,
                bcen.peer.ediv,
            );
        }
        return 1 as ::core::ffi::c_int;
    }
    bcen_pair();
    return 1 as ::core::ffi::c_int;
}
unsafe extern "C" fn ble_central_gattc_ready() {
    bcen.st = BLE_CS_READY as ::core::ffi::c_int as uint8_t;
    ble_app_state();
}
unsafe extern "C" fn ble_central_gattc_fail(mut why: uint8_t, mut code: uint8_t) {
    why as ::core::ffi::c_int == BLE_CF_NO_MIDI as ::core::ffi::c_int;
    bcen_fail(why, code);
}
unsafe extern "C" fn ble_central_gattc_auth(mut code: uint8_t) -> ::core::ffi::c_int {
    return bcen_secure(code);
}
unsafe extern "C" fn ble_central_sec_req(mut auth_req: uint8_t) {
    if auth_req as ::core::ffi::c_uint & 0x4 as ::core::ffi::c_uint != 0 {
        bcen.mitm = 1 as uint8_t;
    }
    if bcen_secure(0 as uint8_t) == 0 {
        ble_gattc_retry();
    }
}
unsafe extern "C" fn ble_central_encrypted() {
    bcen.encrypted = 1 as uint8_t;
    bcen.auth = (if bcen.peer.sec as ::core::ffi::c_uint & 1 as ::core::ffi::c_uint != 0 {
        1 as ::core::ffi::c_uint
    } else {
        0 as ::core::ffi::c_uint
    }) as uint8_t;
    if bcen.pairing == 0 {
        ble_gattc_retry();
    }
}
unsafe extern "C" fn ble_central_paired(
    mut ok: ::core::ffi::c_int,
    mut reason: uint8_t,
    mut auth: uint8_t,
) {
    bcen.pairing = 0 as uint8_t;
    if ok == 0 {
        if bcen.repair as ::core::ffi::c_int == 1 as ::core::ffi::c_int
            && auth == 0
            && reason as ::core::ffi::c_uint != 0x3 as ::core::ffi::c_uint
        {
            bcen_fail(BLE_CF_NEED_MITM as ::core::ffi::c_int as uint8_t, reason);
            return;
        }
        bcen_fail(
            (if reason as ::core::ffi::c_uint == 0x3 as ::core::ffi::c_uint {
                BLE_CF_AUTH as ::core::ffi::c_int
            } else {
                BLE_CF_PAIRING as ::core::ffi::c_int
            }) as uint8_t,
            reason,
        );
        return;
    }
    if bcen.repair as ::core::ffi::c_int == 1 as ::core::ffi::c_int {
        bcen.repair = 2 as uint8_t;
    }
    bcen.late_due = (auth == 0) as ::core::ffi::c_int as uint8_t;
    bcen.encrypted = 1 as uint8_t;
    bcen.auth = auth;
    bcen.gatt_after_keys = 1 as uint8_t;
}
unsafe extern "C" fn ble_central_late_fail(
    mut reason: uint8_t,
    mut at: ::core::ffi::c_int,
) -> ::core::ffi::c_int {
    let mut late: ::core::ffi::c_int = (bcen.late_due as ::core::ffi::c_int != 0
        && reason as ::core::ffi::c_uint == 0x8 as ::core::ffi::c_uint)
        as ::core::ffi::c_int;
    if at == 2 as ::core::ffi::c_int {
        return 0 as ::core::ffi::c_int;
    }
    if late != 0 {
        bcen.late_due = 0 as uint8_t;
    }
    return (at == 0 as ::core::ffi::c_int || late != 0) as ::core::ffi::c_int;
}
unsafe extern "C" fn ble_host_enc_failed(mut err: uint8_t) {
    if ble_ll_central() == 0 {
        return;
    }
    if bcen.pairing != 0 {
        bcen.pairing = 0 as uint8_t;
        bcen_fail(BLE_CF_PAIRING as ::core::ffi::c_int as uint8_t, err);
        return;
    }
    bcen.peer.bonded = 0 as uint8_t;
    bcen_pair();
}
unsafe extern "C" fn ble_central_event() {
    let mut now: uint32_t = 0;
    if ble_ll_central() == 0 {
        return;
    }
    now = ble_hw_time_us();
    if bcen.leave != 0 {
        if ble_ll_tx_room().wrapping_add(4 as uint32_t) >= 1024 as uint32_t
            || now.wrapping_sub(bcen.leave_t) > 1000000 as uint32_t
        {
            bcen.leave = 0 as uint8_t;
            ble_ll_disconnect(BLE_ERR_REMOTE_USER as ::core::ffi::c_int as uint8_t);
        }
        return;
    }
    ble_gattc_event(now);
    if bcen.gatt_after_keys as ::core::ffi::c_int != 0
        && ble_ll_tx_room().wrapping_add(4 as uint32_t) >= 1024 as uint32_t
    {
        bcen.gatt_after_keys = 0 as uint8_t;
        ble_gattc_retry();
    }
    if bcen.repair as ::core::ffi::c_int == 1 as ::core::ffi::c_int && smp_init_rsp_late(now) != 0 {
        bcen.pairing = 0 as uint8_t;
        bcen_fail(
            BLE_CF_NEED_MITM as ::core::ffi::c_int as uint8_t,
            0xff as uint8_t,
        );
    } else if smp_init_timed_out(now) != 0 {
        bcen.pairing = 0 as uint8_t;
        bcen_fail(
            BLE_CF_PAIRING as ::core::ffi::c_int as uint8_t,
            0xff as uint8_t,
        );
    }
}
unsafe extern "C" fn ble_central_sig(mut d: *const uint8_t, mut n: uint16_t) -> uint8_t {
    let mut imin: uint16_t = 0;
    let mut imax: uint16_t = 0;
    let mut lat: uint16_t = 0;
    let mut to: uint16_t = 0;
    if (n as ::core::ffi::c_uint) < 8 as ::core::ffi::c_uint {
        return 1 as uint8_t;
    }
    imin = ble_rd16(d);
    imax = ble_rd16(d.offset(2 as ::core::ffi::c_int as isize));
    lat = ble_rd16(d.offset(4 as ::core::ffi::c_int as isize));
    to = ble_rd16(d.offset(6 as ::core::ffi::c_int as isize));
    if (imin as ::core::ffi::c_uint) < 6 as ::core::ffi::c_uint
        || imin as ::core::ffi::c_int > imax as ::core::ffi::c_int
        || imax as ::core::ffi::c_uint > 3200 as ::core::ffi::c_uint
        || lat as ::core::ffi::c_uint > 499 as ::core::ffi::c_uint
        || (to as ::core::ffi::c_uint) < 10 as ::core::ffi::c_uint
        || to as ::core::ffi::c_uint > 3200 as ::core::ffi::c_uint
        || (to as uint32_t).wrapping_mul(4 as uint32_t)
            <= (1 as uint32_t)
                .wrapping_add(lat as uint32_t)
                .wrapping_mul(imax as uint32_t)
    {
        return 1 as uint8_t;
    }
    ble_ll_conn_update(imin, imax, to);
    return 0 as uint8_t;
}
unsafe extern "C" fn fm1_ble_need_pair() {
    bcen_fail(
        BLE_CF_NEED_PAIR as ::core::ffi::c_int as uint8_t,
        0 as uint8_t,
    );
}
unsafe extern "C" fn ble_app_midi_peek(
    mut pkt: *mut uint32_t,
    mut time_ms: *mut uint32_t,
) -> ::core::ffi::c_int {
    *pkt = fm1_ble_tx_peek(time_ms);
    return (*pkt != 0 as uint32_t) as ::core::ffi::c_int;
}
unsafe extern "C" fn ble_app_midi_pop() {
    fm1_ble_tx_pop();
}
unsafe extern "C" fn ble_app_midi_in(
    mut packet: uint32_t,
    mut time_ms: uint16_t,
    mut last_ms: uint16_t,
) {
    fm1_ble_rx(packet, time_ms, last_ms);
}
unsafe extern "C" fn ble_app_state() {
    fm1_ble_link(
        ble_connected() as uint32_t,
        ble_midi_ready() as uint32_t,
        ble_ll_initiating() as uint32_t,
    );
}
static mut remembered: ble_peer = ble_peer {
    addr: [0; 6],
    addr_rand: 0,
    bonded: 0,
    sec: 0,
    ltk: [0; 16],
    rand: [0; 8],
    ediv: 0,
};
unsafe extern "C" fn ble_app_bond(
    mut rand: *const uint8_t,
    mut ediv: uint16_t,
    mut ltk: *const uint8_t,
) {
}
unsafe extern "C" fn ble_app_peer_id(
    mut irk: *const uint8_t,
    mut addr: *const uint8_t,
    mut random: uint8_t,
) {
}
unsafe extern "C" fn ble_app_central_keys(mut keys: *const ble_keys) {
    remembered = bcen.peer;
    remembered.bonded = ((*keys).has as ::core::ffi::c_uint & 1 as ::core::ffi::c_uint
        != 0 as ::core::ffi::c_uint) as ::core::ffi::c_int as uint8_t;
    remembered.sec = (if (*keys).has as ::core::ffi::c_uint & 4 as ::core::ffi::c_uint != 0 {
        1 as ::core::ffi::c_uint
    } else {
        0 as ::core::ffi::c_uint
    }) as uint8_t;
    remembered.ediv = (*keys).ediv;
    ble_cpy(
        &raw mut remembered.rand as *mut uint8_t,
        &raw const (*keys).rand as *const uint8_t,
        ::core::mem::size_of::<[uint8_t; 8]>() as uint32_t,
    );
    ble_cpy(
        &raw mut remembered.ltk as *mut uint8_t,
        &raw const (*keys).ltk as *const uint8_t,
        ::core::mem::size_of::<[uint8_t; 16]>() as uint32_t,
    );
}
unsafe extern "C" fn fm1_irq_attach(
    mut n: uint32_t,
    mut h: Option<unsafe extern "C" fn() -> ()>,
    mut prio: uint32_t,
) {
    let mut sh: uint32_t = (n & 7 as uint32_t).wrapping_mul(4 as uint32_t);
    ::core::ptr::write_volatile(
        (0x1c7fe00 as ::core::ffi::c_uint as *mut uint32_t).offset(n as isize),
        ::core::mem::transmute::<Option<unsafe extern "C" fn() -> ()>, uintptr_t>(h) as uint32_t,
    );
    ::core::ptr::write_volatile(
        ((0x1eef100 as uint32_t)
            .wrapping_add((4 as uint32_t).wrapping_mul(n >> 3 as ::core::ffi::c_int))
            as *mut uint32_t),
        ::core::ptr::read_volatile(
            (0x1eef100 as uint32_t)
                .wrapping_add((4 as uint32_t).wrapping_mul(n >> 3 as ::core::ffi::c_int))
                as *mut uint32_t,
        ) & !((0xf as uint32_t) << sh)
            | ((prio & 7 as uint32_t) << 1 as ::core::ffi::c_int | 1 as uint32_t) << sh,
    );
}
#[inline]
unsafe extern "C" fn fm1_ticks() -> uint32_t {
    return ::core::ptr::read_volatile(0x10804 as ::core::ffi::c_uint as *mut uint32_t);
}
#[inline]
unsafe extern "C" fn fm1_delay_us(mut us: uint32_t) {
    let mut start: uint32_t =
        ::core::ptr::read_volatile(0x10804 as ::core::ffi::c_uint as *mut uint32_t);
    let mut span: uint32_t = us.wrapping_mul(24 as uint32_t);
    while (::core::ptr::read_volatile(0x10804 as ::core::ffi::c_uint as *mut uint32_t))
        .wrapping_sub(start)
        < span
    {}
}
static mut ble_rf_prog: [uint8_t; 5795] = [
    0x90 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8c as ::core::ffi::c_int as uint8_t,
    0x1c as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x8c as ::core::ffi::c_int as uint8_t,
    0x3e as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1b as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1c as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1d as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1e as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0x41 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0x45 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0x4d as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0x4f as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x47 as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x47 as ::core::ffi::c_int as uint8_t,
    0x1d as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x23 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x23 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x23 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x23 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x23 as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x23 as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x23 as ::core::ffi::c_int as uint8_t,
    0x34 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x23 as ::core::ffi::c_int as uint8_t,
    0x36 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x23 as ::core::ffi::c_int as uint8_t,
    0x37 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0x60 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0x60 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0x68 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0x6c as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0x6e as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0x6f as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x21 as ::core::ffi::c_int as uint8_t,
    0x1e as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x21 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x16 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x31 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x26 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0xa4 as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0x27 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x28 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x29 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2a as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x94 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x21 as ::core::ffi::c_int as uint8_t,
    0x1e as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x21 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x16 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x31 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x4d as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x4e as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x4f as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x29 as ::core::ffi::c_int as uint8_t,
    0x6c as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x2a as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x2c as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x31 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x36 as ::core::ffi::c_int as uint8_t,
    0x6b as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x37 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x39 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x3e as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x43 as ::core::ffi::c_int as uint8_t,
    0x6c as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x44 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x45 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x46 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x4b as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x16 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x31 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x26 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0xa4 as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0x27 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x28 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x29 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2a as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x94 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x92 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x2f as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x4e as ::core::ffi::c_int as uint8_t,
    0x54 as ::core::ffi::c_int as uint8_t,
    0x55 as ::core::ffi::c_int as uint8_t,
    0x2f as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xec as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb0 as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xed as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xee as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xef as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xc8 as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0xf0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0x84 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0xf1 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0xd8 as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0x85 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0xf2 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0xe0 as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0x86 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0xf3 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0xe8 as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0x87 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xf4 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xf0 as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0xf5 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0xf8 as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0x89 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0xf6 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8a as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0xf7 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0xf8 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8c as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0xf9 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0x18 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8d as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0xfa as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0xfb as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x28 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8f as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0xfc as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0xfd as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x91 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xfe as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x92 as ::core::ffi::c_int as uint8_t,
    0x13 as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0x13 as ::core::ffi::c_int as uint8_t,
    0x48 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x93 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x94 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x58 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x95 as ::core::ffi::c_int as uint8_t,
    0x16 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x16 as ::core::ffi::c_int as uint8_t,
    0x60 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x96 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0x68 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x97 as ::core::ffi::c_int as uint8_t,
    0x18 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x18 as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x98 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x99 as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9a as ::core::ffi::c_int as uint8_t,
    0x1b as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x1b as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9b as ::core::ffi::c_int as uint8_t,
    0x1c as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x1c as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9c as ::core::ffi::c_int as uint8_t,
    0x1d as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x1d as ::core::ffi::c_int as uint8_t,
    0x98 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9d as ::core::ffi::c_int as uint8_t,
    0x1e as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x1e as ::core::ffi::c_int as uint8_t,
    0xa0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9e as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0xa8 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9f as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0xb0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa0 as ::core::ffi::c_int as uint8_t,
    0x21 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0x21 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa1 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa2 as ::core::ffi::c_int as uint8_t,
    0x23 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x23 as ::core::ffi::c_int as uint8_t,
    0xc8 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa3 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa4 as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0xd8 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa5 as ::core::ffi::c_int as uint8_t,
    0x26 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0x26 as ::core::ffi::c_int as uint8_t,
    0xe0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa6 as ::core::ffi::c_int as uint8_t,
    0x27 as ::core::ffi::c_int as uint8_t,
    0x13 as ::core::ffi::c_int as uint8_t,
    0x27 as ::core::ffi::c_int as uint8_t,
    0xe8 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa7 as ::core::ffi::c_int as uint8_t,
    0x28 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0x28 as ::core::ffi::c_int as uint8_t,
    0xf0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa8 as ::core::ffi::c_int as uint8_t,
    0x29 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x29 as ::core::ffi::c_int as uint8_t,
    0xf8 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa9 as ::core::ffi::c_int as uint8_t,
    0x2a as ::core::ffi::c_int as uint8_t,
    0x16 as ::core::ffi::c_int as uint8_t,
    0x2a as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xaa as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xab as ::core::ffi::c_int as uint8_t,
    0x2c as ::core::ffi::c_int as uint8_t,
    0x18 as ::core::ffi::c_int as uint8_t,
    0x2c as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xac as ::core::ffi::c_int as uint8_t,
    0x2d as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x2d as ::core::ffi::c_int as uint8_t,
    0x18 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xad as ::core::ffi::c_int as uint8_t,
    0x2e as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0x2e as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xae as ::core::ffi::c_int as uint8_t,
    0x2f as ::core::ffi::c_int as uint8_t,
    0x1b as ::core::ffi::c_int as uint8_t,
    0x2f as ::core::ffi::c_int as uint8_t,
    0x28 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xaf as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0x1c as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xb0 as ::core::ffi::c_int as uint8_t,
    0x31 as ::core::ffi::c_int as uint8_t,
    0x1d as ::core::ffi::c_int as uint8_t,
    0x31 as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xb1 as ::core::ffi::c_int as uint8_t,
    0x32 as ::core::ffi::c_int as uint8_t,
    0x1e as ::core::ffi::c_int as uint8_t,
    0x32 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xb2 as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0x48 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xb3 as ::core::ffi::c_int as uint8_t,
    0x34 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x34 as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xb4 as ::core::ffi::c_int as uint8_t,
    0x35 as ::core::ffi::c_int as uint8_t,
    0x21 as ::core::ffi::c_int as uint8_t,
    0x35 as ::core::ffi::c_int as uint8_t,
    0x58 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xb5 as ::core::ffi::c_int as uint8_t,
    0x36 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0x36 as ::core::ffi::c_int as uint8_t,
    0x60 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xb6 as ::core::ffi::c_int as uint8_t,
    0x37 as ::core::ffi::c_int as uint8_t,
    0x23 as ::core::ffi::c_int as uint8_t,
    0x37 as ::core::ffi::c_int as uint8_t,
    0x68 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xb7 as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0x39 as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0x39 as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xb9 as ::core::ffi::c_int as uint8_t,
    0x3a as ::core::ffi::c_int as uint8_t,
    0x26 as ::core::ffi::c_int as uint8_t,
    0x3a as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xba as ::core::ffi::c_int as uint8_t,
    0x3b as ::core::ffi::c_int as uint8_t,
    0x27 as ::core::ffi::c_int as uint8_t,
    0x3b as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xbb as ::core::ffi::c_int as uint8_t,
    0x3c as ::core::ffi::c_int as uint8_t,
    0x28 as ::core::ffi::c_int as uint8_t,
    0x3c as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xbc as ::core::ffi::c_int as uint8_t,
    0x3d as ::core::ffi::c_int as uint8_t,
    0x29 as ::core::ffi::c_int as uint8_t,
    0x3d as ::core::ffi::c_int as uint8_t,
    0x98 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xbd as ::core::ffi::c_int as uint8_t,
    0x3e as ::core::ffi::c_int as uint8_t,
    0x2a as ::core::ffi::c_int as uint8_t,
    0x3e as ::core::ffi::c_int as uint8_t,
    0xa0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xbe as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0xa8 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xbf as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x2c as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0xb0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x41 as ::core::ffi::c_int as uint8_t,
    0x2d as ::core::ffi::c_int as uint8_t,
    0x41 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xc1 as ::core::ffi::c_int as uint8_t,
    0x42 as ::core::ffi::c_int as uint8_t,
    0x2e as ::core::ffi::c_int as uint8_t,
    0x42 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xc2 as ::core::ffi::c_int as uint8_t,
    0x43 as ::core::ffi::c_int as uint8_t,
    0x2f as ::core::ffi::c_int as uint8_t,
    0x43 as ::core::ffi::c_int as uint8_t,
    0xc8 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xc3 as ::core::ffi::c_int as uint8_t,
    0x44 as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0x44 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xc4 as ::core::ffi::c_int as uint8_t,
    0x45 as ::core::ffi::c_int as uint8_t,
    0x31 as ::core::ffi::c_int as uint8_t,
    0x45 as ::core::ffi::c_int as uint8_t,
    0xd8 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xc5 as ::core::ffi::c_int as uint8_t,
    0x46 as ::core::ffi::c_int as uint8_t,
    0x32 as ::core::ffi::c_int as uint8_t,
    0x46 as ::core::ffi::c_int as uint8_t,
    0xe0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xc6 as ::core::ffi::c_int as uint8_t,
    0x47 as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0x47 as ::core::ffi::c_int as uint8_t,
    0xe8 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xc7 as ::core::ffi::c_int as uint8_t,
    0x48 as ::core::ffi::c_int as uint8_t,
    0x34 as ::core::ffi::c_int as uint8_t,
    0x48 as ::core::ffi::c_int as uint8_t,
    0xf0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xc8 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0x35 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0xf8 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xc9 as ::core::ffi::c_int as uint8_t,
    0x4a as ::core::ffi::c_int as uint8_t,
    0x36 as ::core::ffi::c_int as uint8_t,
    0x4a as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xca as ::core::ffi::c_int as uint8_t,
    0x4b as ::core::ffi::c_int as uint8_t,
    0x37 as ::core::ffi::c_int as uint8_t,
    0x4b as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xcb as ::core::ffi::c_int as uint8_t,
    0x4c as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0x4c as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xcc as ::core::ffi::c_int as uint8_t,
    0x4d as ::core::ffi::c_int as uint8_t,
    0x39 as ::core::ffi::c_int as uint8_t,
    0x4d as ::core::ffi::c_int as uint8_t,
    0x18 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xcd as ::core::ffi::c_int as uint8_t,
    0x4e as ::core::ffi::c_int as uint8_t,
    0x3a as ::core::ffi::c_int as uint8_t,
    0x4e as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xce as ::core::ffi::c_int as uint8_t,
    0x4f as ::core::ffi::c_int as uint8_t,
    0x3b as ::core::ffi::c_int as uint8_t,
    0x4f as ::core::ffi::c_int as uint8_t,
    0x28 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xcf as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x3c as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0x51 as ::core::ffi::c_int as uint8_t,
    0x3d as ::core::ffi::c_int as uint8_t,
    0x51 as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xd1 as ::core::ffi::c_int as uint8_t,
    0x52 as ::core::ffi::c_int as uint8_t,
    0x3e as ::core::ffi::c_int as uint8_t,
    0x52 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xd2 as ::core::ffi::c_int as uint8_t,
    0x53 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x53 as ::core::ffi::c_int as uint8_t,
    0x48 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xd3 as ::core::ffi::c_int as uint8_t,
    0x54 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x54 as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xd4 as ::core::ffi::c_int as uint8_t,
    0x55 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x55 as ::core::ffi::c_int as uint8_t,
    0x58 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xd5 as ::core::ffi::c_int as uint8_t,
    0x56 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x56 as ::core::ffi::c_int as uint8_t,
    0x60 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xd6 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0x68 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xd7 as ::core::ffi::c_int as uint8_t,
    0x58 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x58 as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xd8 as ::core::ffi::c_int as uint8_t,
    0x59 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x59 as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xd9 as ::core::ffi::c_int as uint8_t,
    0x5a as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x5a as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xda as ::core::ffi::c_int as uint8_t,
    0x5b as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x5b as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xdb as ::core::ffi::c_int as uint8_t,
    0x5c as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x5c as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xdc as ::core::ffi::c_int as uint8_t,
    0x5d as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x5d as ::core::ffi::c_int as uint8_t,
    0x98 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xdd as ::core::ffi::c_int as uint8_t,
    0x5e as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x5e as ::core::ffi::c_int as uint8_t,
    0xa0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xde as ::core::ffi::c_int as uint8_t,
    0x5f as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x5f as ::core::ffi::c_int as uint8_t,
    0xa8 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xdf as ::core::ffi::c_int as uint8_t,
    0x60 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x60 as ::core::ffi::c_int as uint8_t,
    0xb0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xe0 as ::core::ffi::c_int as uint8_t,
    0x61 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x61 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xe1 as ::core::ffi::c_int as uint8_t,
    0x62 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x62 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xe2 as ::core::ffi::c_int as uint8_t,
    0x63 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x63 as ::core::ffi::c_int as uint8_t,
    0xc8 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xe3 as ::core::ffi::c_int as uint8_t,
    0x64 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x64 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xe4 as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0xd8 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xe5 as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0xe0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xe6 as ::core::ffi::c_int as uint8_t,
    0x67 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x67 as ::core::ffi::c_int as uint8_t,
    0xe8 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0x68 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x68 as ::core::ffi::c_int as uint8_t,
    0xf0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xe8 as ::core::ffi::c_int as uint8_t,
    0x69 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x69 as ::core::ffi::c_int as uint8_t,
    0xf8 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xe9 as ::core::ffi::c_int as uint8_t,
    0x6a as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x6a as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xea as ::core::ffi::c_int as uint8_t,
    0x6b as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x6b as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xeb as ::core::ffi::c_int as uint8_t,
    0x6c as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x6c as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xec as ::core::ffi::c_int as uint8_t,
    0x6d as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x6d as ::core::ffi::c_int as uint8_t,
    0x18 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xed as ::core::ffi::c_int as uint8_t,
    0x6e as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x6e as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xee as ::core::ffi::c_int as uint8_t,
    0x6f as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x6f as ::core::ffi::c_int as uint8_t,
    0x28 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xef as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xf0 as ::core::ffi::c_int as uint8_t,
    0x71 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x71 as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xf1 as ::core::ffi::c_int as uint8_t,
    0x72 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x72 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xf2 as ::core::ffi::c_int as uint8_t,
    0x73 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x73 as ::core::ffi::c_int as uint8_t,
    0x48 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xf3 as ::core::ffi::c_int as uint8_t,
    0x74 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x74 as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xf4 as ::core::ffi::c_int as uint8_t,
    0x75 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x75 as ::core::ffi::c_int as uint8_t,
    0x58 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xf5 as ::core::ffi::c_int as uint8_t,
    0x76 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x76 as ::core::ffi::c_int as uint8_t,
    0x60 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xf6 as ::core::ffi::c_int as uint8_t,
    0x77 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x77 as ::core::ffi::c_int as uint8_t,
    0x68 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xf7 as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xf8 as ::core::ffi::c_int as uint8_t,
    0x79 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x79 as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xf9 as ::core::ffi::c_int as uint8_t,
    0x7a as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x7a as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xfa as ::core::ffi::c_int as uint8_t,
    0x7b as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x7b as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xfb as ::core::ffi::c_int as uint8_t,
    0x7c as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x7c as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xfc as ::core::ffi::c_int as uint8_t,
    0x7d as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x7d as ::core::ffi::c_int as uint8_t,
    0x98 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xfd as ::core::ffi::c_int as uint8_t,
    0x7e as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x7e as ::core::ffi::c_int as uint8_t,
    0xa0 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xfe as ::core::ffi::c_int as uint8_t,
    0x7f as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x7f as ::core::ffi::c_int as uint8_t,
    0xa8 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x2f as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x54 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x55 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x4e as ::core::ffi::c_int as uint8_t,
    0x42 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x42 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x2c as ::core::ffi::c_int as uint8_t,
    0x42 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x79 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x7a as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8a as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0xb0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0xa0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x32 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0xe0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0xb5 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x91 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x44 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0x43 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0x44 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x13 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0x7f as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x16 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x18 as ::core::ffi::c_int as uint8_t,
    0x77 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x1b as ::core::ffi::c_int as uint8_t,
    0xbe as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x1c as ::core::ffi::c_int as uint8_t,
    0x35 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x1d as ::core::ffi::c_int as uint8_t,
    0xef as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x1e as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x4f as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x21 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x23 as ::core::ffi::c_int as uint8_t,
    0x93 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x26 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x27 as ::core::ffi::c_int as uint8_t,
    0x84 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x28 as ::core::ffi::c_int as uint8_t,
    0x1e as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x29 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x2a as ::core::ffi::c_int as uint8_t,
    0x94 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x31 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x32 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x34 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x35 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x36 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x37 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x39 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x3a as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x3b as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x3c as ::core::ffi::c_int as uint8_t,
    0xf0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x3d as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x3e as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x41 as ::core::ffi::c_int as uint8_t,
    0x87 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x42 as ::core::ffi::c_int as uint8_t,
    0x18 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x43 as ::core::ffi::c_int as uint8_t,
    0xe8 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x44 as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x45 as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x46 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x47 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x48 as ::core::ffi::c_int as uint8_t,
    0xbe as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0x96 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x4b as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x4c as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x4f as ::core::ffi::c_int as uint8_t,
    0x8c as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x51 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x52 as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x53 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x54 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x55 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x56 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0x27 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x58 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x59 as ::core::ffi::c_int as uint8_t,
    0x28 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x5a as ::core::ffi::c_int as uint8_t,
    0xd8 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x5b as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x5c as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x5d as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x5e as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x5f as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x60 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x61 as ::core::ffi::c_int as uint8_t,
    0xdd as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x62 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x63 as ::core::ffi::c_int as uint8_t,
    0xfe as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x64 as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x67 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x68 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x69 as ::core::ffi::c_int as uint8_t,
    0x64 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x6a as ::core::ffi::c_int as uint8_t,
    0x84 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x6b as ::core::ffi::c_int as uint8_t,
    0xdf as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x6c as ::core::ffi::c_int as uint8_t,
    0x47 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x6d as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x6e as ::core::ffi::c_int as uint8_t,
    0x2c as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x6f as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x71 as ::core::ffi::c_int as uint8_t,
    0xe0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x72 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x73 as ::core::ffi::c_int as uint8_t,
    0x9c as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x75 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x76 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x77 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x79 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x7a as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x3a as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x6a as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0xb5 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xc1 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0xa0 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0xc4 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0xa0 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x13 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x16 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x18 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x39 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0x6a as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x1b as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x1c as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x18 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x62 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x58 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x45 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xe5 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x34 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0x9a as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0xa6 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x9a as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0xa6 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x13 as ::core::ffi::c_int as uint8_t,
    0x9a as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0xa6 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x16 as ::core::ffi::c_int as uint8_t,
    0x9a as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0xa6 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x18 as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x9a as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0xa6 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x1b as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x1c as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x1d as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x1e as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x21 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x23 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x26 as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x27 as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x28 as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x29 as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x2a as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x2c as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x2d as ::core::ffi::c_int as uint8_t,
    0x1d as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x2e as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x2f as ::core::ffi::c_int as uint8_t,
    0x1c as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x31 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x32 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x34 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x35 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x36 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x37 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x39 as ::core::ffi::c_int as uint8_t,
    0x2e as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x3a as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x3b as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x3c as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x3d as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x3e as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x41 as ::core::ffi::c_int as uint8_t,
    0x60 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x42 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x43 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x44 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x45 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x46 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x47 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x13 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x1b as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x1d as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x21 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x16 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x18 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x1c as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x1e as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x23 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0x32 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x26 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x27 as ::core::ffi::c_int as uint8_t,
    0xe5 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x28 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x29 as ::core::ffi::c_int as uint8_t,
    0xcc as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x2a as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x8a as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x2c as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x2d as ::core::ffi::c_int as uint8_t,
    0xca as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x2e as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x2f as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x31 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x32 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x34 as ::core::ffi::c_int as uint8_t,
    0xb6 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x35 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x36 as ::core::ffi::c_int as uint8_t,
    0x99 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x37 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0x42 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x39 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x3a as ::core::ffi::c_int as uint8_t,
    0xe6 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x3b as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x3c as ::core::ffi::c_int as uint8_t,
    0xaf as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x3d as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x3e as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x44 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x41 as ::core::ffi::c_int as uint8_t,
    0x5b as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x42 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x43 as ::core::ffi::c_int as uint8_t,
    0xcc as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x44 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x45 as ::core::ffi::c_int as uint8_t,
    0x8a as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x46 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x47 as ::core::ffi::c_int as uint8_t,
    0x99 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x48 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0x43 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x4a as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x4b as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x4c as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x51 as ::core::ffi::c_int as uint8_t,
    0x4f as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x52 as ::core::ffi::c_int as uint8_t,
    0xa4 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x53 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x54 as ::core::ffi::c_int as uint8_t,
    0xed as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x55 as ::core::ffi::c_int as uint8_t,
    0xda as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x56 as ::core::ffi::c_int as uint8_t,
    0x54 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0x6b as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x58 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x59 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x5a as ::core::ffi::c_int as uint8_t,
    0xd6 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x5b as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x5c as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x5d as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x5f as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x2a as ::core::ffi::c_int as uint8_t,
    0x94 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0x27 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x39 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x37 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0xc4 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x1b as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x3c as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x6a as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x54 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x16 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x31 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x5f as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x5f as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x5f as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x5f as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x5f as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x5f as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x5f as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x5f as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x5f as ::core::ffi::c_int as uint8_t,
    0x62 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x5f as ::core::ffi::c_int as uint8_t,
    0x62 as ::core::ffi::c_int as uint8_t,
    0x59 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x5f as ::core::ffi::c_int as uint8_t,
    0x62 as ::core::ffi::c_int as uint8_t,
    0xd9 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0x2a as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0x6a as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0xea as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x58 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x58 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x58 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x58 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x58 as ::core::ffi::c_int as uint8_t,
    0xc3 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x58 as ::core::ffi::c_int as uint8_t,
    0xc3 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x58 as ::core::ffi::c_int as uint8_t,
    0xc3 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1c as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1c as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x9c as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0x13 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0x13 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0x93 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0x93 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0x93 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0x93 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0x93 as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0x93 as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0x93 as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0x93 as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0x93 as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0x93 as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x67 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x43 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0xc3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0xc3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0xc3 as ::core::ffi::c_int as uint8_t,
    0x18 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0xc3 as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0xc3 as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0xc3 as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0xc3 as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0xc3 as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0xc3 as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0x2a as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0x6a as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0x6a as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0x6a as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x29 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x29 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x41 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x41 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x41 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x41 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x41 as ::core::ffi::c_int as uint8_t,
    0x26 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x41 as ::core::ffi::c_int as uint8_t,
    0x26 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x41 as ::core::ffi::c_int as uint8_t,
    0xa6 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x41 as ::core::ffi::c_int as uint8_t,
    0xa6 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x41 as ::core::ffi::c_int as uint8_t,
    0xa6 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x27 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0x67 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0x3a as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xfa as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xfa as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xfa as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0xa0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0xa0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0xa0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0xa0 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0xa0 as ::core::ffi::c_int as uint8_t,
    0x52 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0x9b as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0x9b as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0x9b as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0x9b as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0x9b as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0x9b as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0x9b as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0xf2 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0xf2 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0xf2 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0xf2 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0xf2 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0xf2 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0xf2 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0x3a as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0xf2 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0x3a as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0x34 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0xb4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0xb4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0xb4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0xb4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0xb4 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x16 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0xea as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x58 as ::core::ffi::c_int as uint8_t,
    0xc3 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0x93 as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x67 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0x93 as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x67 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0x93 as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x67 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0xc3 as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0xc3 as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0x6a as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0x6a as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0xc3 as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x9c as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0x6a as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x29 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x29 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x41 as ::core::ffi::c_int as uint8_t,
    0xa6 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xfa as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xfa as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0x9b as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0x9b as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0xa0 as ::core::ffi::c_int as uint8_t,
    0x52 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0xa0 as ::core::ffi::c_int as uint8_t,
    0x52 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x9c as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0xb4 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0xea as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0xea as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0xea as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0xea as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0xea as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0xea as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0xea as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0xea as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0xea as ::core::ffi::c_int as uint8_t,
    0x8d as ::core::ffi::c_int as uint8_t,
    0x32 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0x3a as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x32 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0x3a as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0xb7 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0xb4 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0xb7 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x91 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0xb4 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0xb4 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x32 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x64 as ::core::ffi::c_int as uint8_t,
    0x3a as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x32 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x64 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0x13 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0xb6 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0xb2 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0xb3 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0xb7 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x8c as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0xb3 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x8c as ::core::ffi::c_int as uint8_t,
    0x1e as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0xb7 as ::core::ffi::c_int as uint8_t,
    0x81 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x29 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x41 as ::core::ffi::c_int as uint8_t,
    0xa6 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x1e as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x86 as ::core::ffi::c_int as uint8_t,
    0x61 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x18 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x61 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x86 as ::core::ffi::c_int as uint8_t,
    0x61 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x61 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x86 as ::core::ffi::c_int as uint8_t,
    0x61 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x61 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x21 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x86 as ::core::ffi::c_int as uint8_t,
    0x61 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x1b as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x61 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x86 as ::core::ffi::c_int as uint8_t,
    0x62 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x1c as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x62 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x23 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x86 as ::core::ffi::c_int as uint8_t,
    0x62 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x1d as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x62 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x9c as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x9c as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x9c as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x9c as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x26 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x27 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x83 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x13 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x16 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x58 as ::core::ffi::c_int as uint8_t,
    0xc3 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0xfd as ::core::ffi::c_int as uint8_t,
    0xa7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0xc9 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa2 as ::core::ffi::c_int as uint8_t,
    0xea as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0xd8 as ::core::ffi::c_int as uint8_t,
    0xc3 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x59 as ::core::ffi::c_int as uint8_t,
    0x93 as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x67 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x79 as ::core::ffi::c_int as uint8_t,
    0x93 as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x67 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x79 as ::core::ffi::c_int as uint8_t,
    0x93 as ::core::ffi::c_int as uint8_t,
    0x3b as ::core::ffi::c_int as uint8_t,
    0x67 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0xd9 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0xd9 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0xcb as ::core::ffi::c_int as uint8_t,
    0x78 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0xcb as ::core::ffi::c_int as uint8_t,
    0x7c as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0x6a as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x27 as ::core::ffi::c_int as uint8_t,
    0x6a as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0xcb as ::core::ffi::c_int as uint8_t,
    0x7c as ::core::ffi::c_int as uint8_t,
    0x44 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x9c as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x27 as ::core::ffi::c_int as uint8_t,
    0x6a as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x29 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x66 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x29 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0xfd as ::core::ffi::c_int as uint8_t,
    0xa7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xfa as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xfa as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0xb7 as ::core::ffi::c_int as uint8_t,
    0x85 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0xb7 as ::core::ffi::c_int as uint8_t,
    0x85 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0xd9 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0xa0 as ::core::ffi::c_int as uint8_t,
    0x52 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x70 as ::core::ffi::c_int as uint8_t,
    0xa0 as ::core::ffi::c_int as uint8_t,
    0x52 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x9c as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0x61 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xfa as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xe9 as ::core::ffi::c_int as uint8_t,
    0xfa as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xe9 as ::core::ffi::c_int as uint8_t,
    0xfb as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0xe7 as ::core::ffi::c_int as uint8_t,
    0xe9 as ::core::ffi::c_int as uint8_t,
    0xfb as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x71 as ::core::ffi::c_int as uint8_t,
    0xa0 as ::core::ffi::c_int as uint8_t,
    0x52 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x86 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x86 as ::core::ffi::c_int as uint8_t,
    0x61 as ::core::ffi::c_int as uint8_t,
    0x86 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x86 as ::core::ffi::c_int as uint8_t,
    0x61 as ::core::ffi::c_int as uint8_t,
    0x86 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x86 as ::core::ffi::c_int as uint8_t,
    0x61 as ::core::ffi::c_int as uint8_t,
    0x86 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x86 as ::core::ffi::c_int as uint8_t,
    0x61 as ::core::ffi::c_int as uint8_t,
    0x86 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x86 as ::core::ffi::c_int as uint8_t,
    0x62 as ::core::ffi::c_int as uint8_t,
    0x86 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x86 as ::core::ffi::c_int as uint8_t,
    0x62 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0xd8 as ::core::ffi::c_int as uint8_t,
    0xc3 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0xc8 as ::core::ffi::c_int as uint8_t,
    0xc3 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x9c as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x79 as ::core::ffi::c_int as uint8_t,
    0x93 as ::core::ffi::c_int as uint8_t,
    0x3b as ::core::ffi::c_int as uint8_t,
    0x67 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0xd9 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0xd9 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0xd9 as ::core::ffi::c_int as uint8_t,
    0x7f as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0xd9 as ::core::ffi::c_int as uint8_t,
    0x7f as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0xd9 as ::core::ffi::c_int as uint8_t,
    0x7f as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0xd9 as ::core::ffi::c_int as uint8_t,
    0x7f as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0xd9 as ::core::ffi::c_int as uint8_t,
    0x7f as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x4b as ::core::ffi::c_int as uint8_t,
    0x7c as ::core::ffi::c_int as uint8_t,
    0x44 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x5b as ::core::ffi::c_int as uint8_t,
    0x7c as ::core::ffi::c_int as uint8_t,
    0x44 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x5b as ::core::ffi::c_int as uint8_t,
    0x7c as ::core::ffi::c_int as uint8_t,
    0x44 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x1b as ::core::ffi::c_int as uint8_t,
    0x7c as ::core::ffi::c_int as uint8_t,
    0x44 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x1b as ::core::ffi::c_int as uint8_t,
    0x7c as ::core::ffi::c_int as uint8_t,
    0x44 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x16 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x31 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x26 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0xa4 as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0x27 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x28 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x29 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2a as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x94 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0xb5 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xac as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x16 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x31 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0x88 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x4d as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x4e as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x4f as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x26 as ::core::ffi::c_int as uint8_t,
    0x37 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x27 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x28 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x29 as ::core::ffi::c_int as uint8_t,
    0x6c as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x2a as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x2c as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x31 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x2d as ::core::ffi::c_int as uint8_t,
    0x6a as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x2e as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x2f as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x32 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x34 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x35 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x36 as ::core::ffi::c_int as uint8_t,
    0xec as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x37 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0xb7 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x39 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x3e as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x3a as ::core::ffi::c_int as uint8_t,
    0xeb as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x3b as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x3c as ::core::ffi::c_int as uint8_t,
    0xb6 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x3d as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x38 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x41 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x42 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x43 as ::core::ffi::c_int as uint8_t,
    0x6b as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x44 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x45 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x46 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x4b as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x47 as ::core::ffi::c_int as uint8_t,
    0x6a as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x48 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x49 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x4a as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x4c as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x13 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0x26 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x1b as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x1d as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0x26 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x21 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x23 as ::core::ffi::c_int as uint8_t,
    0x23 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0x32 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x8f as ::core::ffi::c_int as uint8_t,
    0xd1 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x18 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x18 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x91 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x26 as ::core::ffi::c_int as uint8_t,
    0x55 as ::core::ffi::c_int as uint8_t,
    0x55 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0xab as ::core::ffi::c_int as uint8_t,
    0xaa as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xaa as ::core::ffi::c_int as uint8_t,
    0xaa as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x55 as ::core::ffi::c_int as uint8_t,
    0x55 as ::core::ffi::c_int as uint8_t,
    0xc8 as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0x56 as ::core::ffi::c_int as uint8_t,
    0x55 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x55 as ::core::ffi::c_int as uint8_t,
    0x55 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x7a as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa6 as ::core::ffi::c_int as uint8_t,
    0x79 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0x6f as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xe0 as ::core::ffi::c_int as uint8_t,
    0x7f as ::core::ffi::c_int as uint8_t,
    0xa0 as ::core::ffi::c_int as uint8_t,
    0x79 as ::core::ffi::c_int as uint8_t,
    0x1b as ::core::ffi::c_int as uint8_t,
    0x8a as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xfe as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xee as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x2c as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0xf5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xfe as ::core::ffi::c_int as uint8_t,
    0x9f as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xa0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xec as ::core::ffi::c_int as uint8_t,
    0x9f as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x3a as ::core::ffi::c_int as uint8_t,
    0xa5 as ::core::ffi::c_int as uint8_t,
    0x6b as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xf0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xf8 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xec as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xf0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0xec as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0xec as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x5c as ::core::ffi::c_int as uint8_t,
    0xf3 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xfc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0xec as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x8d as ::core::ffi::c_int as uint8_t,
    0xef as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x60 as ::core::ffi::c_int as uint8_t,
    0x8e as ::core::ffi::c_int as uint8_t,
    0xef as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x60 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0xed as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xf8 as ::core::ffi::c_int as uint8_t,
    0xa0 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xfc as ::core::ffi::c_int as uint8_t,
    0xc0 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0xec as ::core::ffi::c_int as uint8_t,
    0x7f as ::core::ffi::c_int as uint8_t,
    0x99 as ::core::ffi::c_int as uint8_t,
    0x29 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0xfb as ::core::ffi::c_int as uint8_t,
    0x9f as ::core::ffi::c_int as uint8_t,
    0x9f as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x40 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x7 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x8 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x13 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x14 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x13 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x13 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x16 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x18 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x1a as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x1b as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x1c as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0xa as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x1d as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x1e as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x1e as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x1e as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x21 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x21 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x22 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x1e as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x1e as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x23 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x24 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x25 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x3 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0xb7 as ::core::ffi::c_int as uint8_t,
    0x85 as ::core::ffi::c_int as uint8_t,
    0xe as ::core::ffi::c_int as uint8_t,
    0x65 as ::core::ffi::c_int as uint8_t,
    0xd0 as ::core::ffi::c_int as uint8_t,
    0xb7 as ::core::ffi::c_int as uint8_t,
    0x8d as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x47 as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x47 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x4 as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x1c as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x3c as ::core::ffi::c_int as uint8_t,
    0x80 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x3c as ::core::ffi::c_int as uint8_t,
    0x84 as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x3c as ::core::ffi::c_int as uint8_t,
    0x8c as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x3c as ::core::ffi::c_int as uint8_t,
    0x9c as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x3c as ::core::ffi::c_int as uint8_t,
    0xbc as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x3c as ::core::ffi::c_int as uint8_t,
    0xbc as ::core::ffi::c_int as uint8_t,
    0x10 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x77 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0x61 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0x77 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0x61 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0xf7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0x61 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0xf7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0x61 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x9 as ::core::ffi::c_int as uint8_t,
    0xf7 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0xb8 as ::core::ffi::c_int as uint8_t,
    0x61 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x3c as ::core::ffi::c_int as uint8_t,
    0xbc as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xc as ::core::ffi::c_int as uint8_t,
    0x3c as ::core::ffi::c_int as uint8_t,
    0xbc as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x16 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x47 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0x1c as ::core::ffi::c_int as uint8_t,
    0x3c as ::core::ffi::c_int as uint8_t,
    0xbc as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0x1c as ::core::ffi::c_int as uint8_t,
    0x3c as ::core::ffi::c_int as uint8_t,
    0xbc as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0x5c as ::core::ffi::c_int as uint8_t,
    0x3c as ::core::ffi::c_int as uint8_t,
    0xbc as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xdc as ::core::ffi::c_int as uint8_t,
    0x3c as ::core::ffi::c_int as uint8_t,
    0xbc as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xdc as ::core::ffi::c_int as uint8_t,
    0x3d as ::core::ffi::c_int as uint8_t,
    0xbc as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xdc as ::core::ffi::c_int as uint8_t,
    0x3f as ::core::ffi::c_int as uint8_t,
    0xbc as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xdc as ::core::ffi::c_int as uint8_t,
    0x7f as ::core::ffi::c_int as uint8_t,
    0xbc as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xdc as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0xbc as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xdc as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0xbd as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xdc as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0xbf as ::core::ffi::c_int as uint8_t,
    0x50 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xdc as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0xbf as ::core::ffi::c_int as uint8_t,
    0x51 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xdc as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0xbf as ::core::ffi::c_int as uint8_t,
    0x53 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xdc as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0xbf as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0x12 as ::core::ffi::c_int as uint8_t,
    0xdc as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
    0xbf as ::core::ffi::c_int as uint8_t,
    0x57 as ::core::ffi::c_int as uint8_t,
    0x16 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x1 as ::core::ffi::c_int as uint8_t,
    0x3b as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0x5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x47 as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0x6b as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x6 as ::core::ffi::c_int as uint8_t,
    0x47 as ::core::ffi::c_int as uint8_t,
    0x90 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x28 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0xb as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x29 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0xd as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x2a as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0xf as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x11 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x2c as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x1b as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x2d as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x1d as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x2e as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x1f as ::core::ffi::c_int as uint8_t,
    0x26 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x2f as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x21 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x30 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x13 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x31 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x15 as ::core::ffi::c_int as uint8_t,
    0x2b as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x32 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x17 as ::core::ffi::c_int as uint8_t,
    0x26 as ::core::ffi::c_int as uint8_t,
    0x8b as ::core::ffi::c_int as uint8_t,
    0x33 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0x82 as ::core::ffi::c_int as uint8_t,
    0x19 as ::core::ffi::c_int as uint8_t,
    0x20 as ::core::ffi::c_int as uint8_t,
    0xff as ::core::ffi::c_int as uint8_t,
];
static mut ble_rf_addr: [uint32_t; 43] = [
    0x11900 as ::core::ffi::c_uint,
    0x11904 as ::core::ffi::c_uint,
    0x11908 as ::core::ffi::c_uint,
    0x1190c as ::core::ffi::c_uint,
    0x11910 as ::core::ffi::c_uint,
    0x11914 as ::core::ffi::c_uint,
    0x11918 as ::core::ffi::c_uint,
    0x1191c as ::core::ffi::c_uint,
    0x11920 as ::core::ffi::c_uint,
    0x11924 as ::core::ffi::c_uint,
    0x11928 as ::core::ffi::c_uint,
    0x1192c as ::core::ffi::c_uint,
    0x11930 as ::core::ffi::c_uint,
    0x11934 as ::core::ffi::c_uint,
    0x11938 as ::core::ffi::c_uint,
    0x1193c as ::core::ffi::c_uint,
    0x11940 as ::core::ffi::c_uint,
    0x11944 as ::core::ffi::c_uint,
    0x11950 as ::core::ffi::c_uint,
    0x11954 as ::core::ffi::c_uint,
    0x1195c as ::core::ffi::c_uint,
    0x11960 as ::core::ffi::c_uint,
    0x11964 as ::core::ffi::c_uint,
    0x14028 as ::core::ffi::c_uint,
    0x1402c as ::core::ffi::c_uint,
    0x14030 as ::core::ffi::c_uint,
    0x14040 as ::core::ffi::c_uint,
    0x14044 as ::core::ffi::c_uint,
    0x14048 as ::core::ffi::c_uint,
    0x1404c as ::core::ffi::c_uint,
    0x14050 as ::core::ffi::c_uint,
    0x1405c as ::core::ffi::c_uint,
    0x30308 as ::core::ffi::c_uint,
    0x3030c as ::core::ffi::c_uint,
    0x30f00 as ::core::ffi::c_uint,
    0x30f04 as ::core::ffi::c_uint,
    0x31004 as ::core::ffi::c_uint,
    0x31100 as ::core::ffi::c_uint,
    0x31104 as ::core::ffi::c_uint,
    0x31330 as ::core::ffi::c_uint,
    0x31334 as ::core::ffi::c_uint,
    0x31338 as ::core::ffi::c_uint,
    0x31348 as ::core::ffi::c_uint,
];
static mut ble_rf_agc: [uint32_t; 128] = [
    0x8000b6 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8009b5 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8012b4 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x801bb3 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8024b2 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x802db1 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8036b0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x803fb0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8047b0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x804fb0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8057b0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8057b0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8057b0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8057b0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8057b0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8057b0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8057b0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8057b0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8057b0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8057b0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8057b0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8057b0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8057b0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8057b0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8057b0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8057b0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8057b0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8057b0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8057b0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x8057b0 as ::core::ffi::c_uint,
    0xf0 as ::core::ffi::c_uint,
    0x45103081 as ::core::ffi::c_uint,
    0x1c61 as ::core::ffi::c_uint,
    0x49289208 as ::core::ffi::c_uint,
    0x1c61 as ::core::ffi::c_uint,
    0x8a28a248 as ::core::ffi::c_uint,
    0x28a2 as ::core::ffi::c_uint,
    0x8a28a28a as ::core::ffi::c_uint,
    0x28a2 as ::core::ffi::c_uint,
    0x5d75d74a as ::core::ffi::c_uint,
    0x75d7 as ::core::ffi::c_uint,
    0x5d75d75d as ::core::ffi::c_uint,
    0x75d7 as ::core::ffi::c_uint,
    0x5d75d75d as ::core::ffi::c_uint,
    0x75d7 as ::core::ffi::c_uint,
    0x5d75d75d as ::core::ffi::c_uint,
    0x75d7 as ::core::ffi::c_uint,
    0 as ::core::ffi::c_uint,
    0 as ::core::ffi::c_uint,
    0 as ::core::ffi::c_uint,
    0 as ::core::ffi::c_uint,
    0x82040000 as ::core::ffi::c_uint,
    0x830 as ::core::ffi::c_uint,
    0x85103082 as ::core::ffi::c_uint,
    0x1871 as ::core::ffi::c_uint,
    0x5d75d747 as ::core::ffi::c_uint,
    0x75d7 as ::core::ffi::c_uint,
    0x5d75d75d as ::core::ffi::c_uint,
    0x75d7 as ::core::ffi::c_uint,
    0x5d75d75d as ::core::ffi::c_uint,
    0x75d7 as ::core::ffi::c_uint,
    0x5d75d75d as ::core::ffi::c_uint,
    0x75d7 as ::core::ffi::c_uint,
    0x40000000 as ::core::ffi::c_uint,
    0x410 as ::core::ffi::c_uint,
    0x3082081 as ::core::ffi::c_uint,
    0x1041 as ::core::ffi::c_uint,
    0x4104104 as ::core::ffi::c_uint,
    0x1441 as ::core::ffi::c_uint,
    0x45145145 as ::core::ffi::c_uint,
    0x1851 as ::core::ffi::c_uint,
    0x5d75d746 as ::core::ffi::c_uint,
    0x75d7 as ::core::ffi::c_uint,
    0x5d75d75d as ::core::ffi::c_uint,
    0x75d7 as ::core::ffi::c_uint,
    0x5d75d75d as ::core::ffi::c_uint,
    0x75d7 as ::core::ffi::c_uint,
    0x5d75d75d as ::core::ffi::c_uint,
    0x75d7 as ::core::ffi::c_uint,
    0xeeb6caea as ::core::ffi::c_uint,
    0xc70b as ::core::ffi::c_uint,
    0xf6d74cf2 as ::core::ffi::c_uint,
    0xe78d as ::core::ffi::c_uint,
    0xfef7cefa as ::core::ffi::c_uint,
    0xf as ::core::ffi::c_uint,
    0x85103081 as ::core::ffi::c_uint,
    0x2071 as ::core::ffi::c_uint,
    0x8d30b289 as ::core::ffi::c_uint,
    0x40f3 as ::core::ffi::c_uint,
    0x10410410 as ::core::ffi::c_uint,
    0x4104 as ::core::ffi::c_uint,
    0x10410410 as ::core::ffi::c_uint,
    0x4104 as ::core::ffi::c_uint,
    0xfffff800 as ::core::ffi::c_uint,
    0xffff as ::core::ffi::c_uint,
    0x700 as ::core::ffi::c_uint,
    0 as ::core::ffi::c_uint,
    0xff as ::core::ffi::c_uint,
    0 as ::core::ffi::c_uint,
];
static mut ble_rf_fields: [uint8_t; 208] = [
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    13 as ::core::ffi::c_int as uint8_t,
    4 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    1 as ::core::ffi::c_int as uint8_t,
    19 as ::core::ffi::c_int as uint8_t,
    4 as ::core::ffi::c_int as uint8_t,
    1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    24 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    1 as ::core::ffi::c_int as uint8_t,
    1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    1 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    9 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    1 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    15 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    1 as ::core::ffi::c_int as uint8_t,
    4 as ::core::ffi::c_int as uint8_t,
    22 as ::core::ffi::c_int as uint8_t,
    4 as ::core::ffi::c_int as uint8_t,
    1 as ::core::ffi::c_int as uint8_t,
    5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    24 as ::core::ffi::c_int as uint8_t,
    8 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    25 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    42 as ::core::ffi::c_int as uint8_t,
    10 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    42 as ::core::ffi::c_int as uint8_t,
    14 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    32 as ::core::ffi::c_int as uint8_t,
    7 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    33 as ::core::ffi::c_int as uint8_t,
    15 as ::core::ffi::c_int as uint8_t,
    1 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    36 as ::core::ffi::c_int as uint8_t,
    17 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    37 as ::core::ffi::c_int as uint8_t,
    25 as ::core::ffi::c_int as uint8_t,
    1 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    40 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    8 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    41 as ::core::ffi::c_int as uint8_t,
    8 as ::core::ffi::c_int as uint8_t,
    8 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    42 as ::core::ffi::c_int as uint8_t,
    16 as ::core::ffi::c_int as uint8_t,
    8 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    43 as ::core::ffi::c_int as uint8_t,
    24 as ::core::ffi::c_int as uint8_t,
    8 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    44 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    8 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    45 as ::core::ffi::c_int as uint8_t,
    8 as ::core::ffi::c_int as uint8_t,
    8 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    46 as ::core::ffi::c_int as uint8_t,
    16 as ::core::ffi::c_int as uint8_t,
    8 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    47 as ::core::ffi::c_int as uint8_t,
    24 as ::core::ffi::c_int as uint8_t,
    8 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    4 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    8 as ::core::ffi::c_int as uint8_t,
    4 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    12 as ::core::ffi::c_int as uint8_t,
    6 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    16 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    20 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    1 as ::core::ffi::c_int as uint8_t,
    6 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    5 as ::core::ffi::c_int as uint8_t,
    6 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    9 as ::core::ffi::c_int as uint8_t,
    6 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    13 as ::core::ffi::c_int as uint8_t,
    6 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    17 as ::core::ffi::c_int as uint8_t,
    6 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    21 as ::core::ffi::c_int as uint8_t,
    6 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    26 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    8 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    27 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    8 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    28 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    8 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    29 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    8 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    136 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    1 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    136 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    136 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    3 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    136 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    5 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    136 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    7 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    136 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    9 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    136 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    11 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    136 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    12 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    136 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    14 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    136 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    16 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    136 as ::core::ffi::c_int as uint8_t,
    2 as ::core::ffi::c_int as uint8_t,
    19 as ::core::ffi::c_int as uint8_t,
    0 as ::core::ffi::c_int as uint8_t,
    136 as ::core::ffi::c_int as uint8_t,
];
static mut fm1_ble_bc: C2RustUnnamed_4 = C2RustUnnamed_4 {
    now: 0,
    irqs: 0,
    prev: 0,
    prev_irqs: 0,
    op: 0,
    gop: 0,
    addr: 0,
    prev_op: 0,
    prev_gop: 0,
    prev_addr: 0,
    stop: 0,
    prev_stop: 0,
};
static mut fm1_ble_step_at: [uint32_t; 16] = [0; 16];
#[inline(always)]
unsafe extern "C" fn fm1_ble_step(mut step: uint32_t) {
    ::core::ptr::write_volatile(
        &raw mut fm1_ble_bc.now as *mut uint32_t,
        0xb1000000 as uint32_t
            | (step & 0xff as uint32_t) << 16 as ::core::ffi::c_int
            | ::core::ptr::read_volatile(&raw const fm1_ble_bc.now) & 0xffff as uint32_t,
    );
    if fm1_ble_step_at[(step & 15 as uint32_t) as usize] == 0 {
        fm1_ble_step_at[(step & 15 as uint32_t) as usize] = (1 as uint32_t).wrapping_add(
            fm1_ticks().wrapping_div((1000 as uint32_t).wrapping_mul(24 as uint32_t)),
        );
    }
}
static mut fm1_ble_rf_stat: fm1_ble_rf_stat = fm1_ble_rf_stat {
    ops: 0,
    bbp_timeouts: 0,
    spi_timeouts: 0,
    lut_words: 0,
    trims: 0,
    skipped: 0,
    delay_us: 0,
    sections: 0,
    scan_result: 0,
    group_op: 0,
    ran: 0,
    scan_found: 0,
    scan_band: 0,
    scan_steps: 0,
    bad_op: 0,
    burst: 0,
    section: 0,
};
unsafe extern "C" fn fm1_ble_rf_section(mut g: uint32_t) {
    ::core::ptr::write_volatile(
        &raw mut fm1_ble_rf_stat.section as *mut uint8_t,
        g as uint8_t,
    );
    fm1_ble_rf_stat.group_op = fm1_ble_rf_stat.ops;
    ::core::ptr::write_volatile(
        &raw mut fm1_ble_bc.now as *mut uint32_t,
        ::core::ptr::read_volatile(&raw const fm1_ble_bc.now) & 0xffff0000 as uint32_t
            | (fm1_ble_rf_stat.ops >> 8 as ::core::ffi::c_int & 0xff as uint32_t)
                << 8 as ::core::ffi::c_int
            | g & 0xff as uint32_t,
    );
    fm1_ble_rf_stat.sections = (fm1_ble_rf_stat.sections as ::core::ffi::c_uint
        | (1 as ::core::ffi::c_uint) << (g & 31 as uint32_t))
        as uint32_t;
}
unsafe extern "C" fn fm1_bbp(mut reg: uint32_t, mut data: uint32_t, mut rd: uint32_t) -> uint32_t {
    let mut c: uint32_t = 0x80000 as uint32_t
        | rd << 16 as ::core::ffi::c_int
        | reg << 8 as ::core::ffi::c_int
        | data;
    let mut i: uint32_t = 0;
    ::core::ptr::write_volatile(
        &raw mut fm1_ble_bc.addr as *mut uint32_t,
        0xbb0000 as uint32_t
            | (reg & 0xff as uint32_t) << 8 as ::core::ffi::c_int
            | data & 0xff as uint32_t,
    );
    ::core::ptr::write_volatile((0x3101c as ::core::ffi::c_uint as *mut uint32_t), c);
    ::core::ptr::write_volatile(
        (0x3101c as ::core::ffi::c_uint as *mut uint32_t),
        c | (1 as uint32_t) << 17 as ::core::ffi::c_int,
    );
    i = 0 as uint32_t;
    while i < 1000 as uint32_t
        && ::core::ptr::read_volatile(0x3101c as ::core::ffi::c_uint as *mut uint32_t)
            & (1 as uint32_t) << 17 as ::core::ffi::c_int
            != 0
    {
        i = i.wrapping_add(1);
    }
    if i == 1000 as uint32_t {
        fm1_ble_rf_stat.bbp_timeouts = fm1_ble_rf_stat.bbp_timeouts.wrapping_add(1);
    }
    return ::core::ptr::read_volatile(0x3101c as ::core::ffi::c_uint as *mut uint32_t)
        & 0xff as uint32_t;
}
unsafe extern "C" fn fm1_bbp_win_wr(mut w: uint32_t, mut entry: uint32_t, mut v: uint32_t) {
    fm1_bbp(
        (0xc9 as uint32_t).wrapping_add((4 as uint32_t).wrapping_mul(w)),
        entry,
        0 as uint32_t,
    );
    fm1_bbp(
        (0xca as uint32_t).wrapping_add((4 as uint32_t).wrapping_mul(w)),
        v & 0xff as uint32_t,
        0 as uint32_t,
    );
    fm1_bbp(
        (0xc8 as uint32_t).wrapping_add((4 as uint32_t).wrapping_mul(w)),
        1 as uint32_t,
        0 as uint32_t,
    );
}
unsafe extern "C" fn fm1_bbp_win_rd(mut w: uint32_t, mut entry: uint32_t) -> uint32_t {
    fm1_bbp(
        (0xc9 as uint32_t).wrapping_add((4 as uint32_t).wrapping_mul(w)),
        entry,
        0 as uint32_t,
    );
    fm1_bbp(
        (0xc8 as uint32_t).wrapping_add((4 as uint32_t).wrapping_mul(w)),
        2 as uint32_t,
        0 as uint32_t,
    );
    return fm1_bbp(
        (0xcb as uint32_t).wrapping_add((4 as uint32_t).wrapping_mul(w)),
        0 as uint32_t,
        1 as uint32_t,
    );
}
unsafe extern "C" fn fm1_rfspi(mut addr: uint32_t, mut cmd: uint32_t, mut data: uint32_t) {
    let mut i: uint32_t = 0;
    ::core::ptr::write_volatile(
        &raw mut fm1_ble_bc.addr as *mut uint32_t,
        0x5b0000 as uint32_t
            | (cmd & 0xf as uint32_t) << 8 as ::core::ffi::c_int
            | addr & 0xff as uint32_t,
    );
    i = 0 as uint32_t;
    while i < 1000 as uint32_t
        && ::core::ptr::read_volatile(0x14028 as ::core::ffi::c_uint as *mut uint32_t)
            >> 20 as ::core::ffi::c_int
            & 7 as uint32_t
            != 0
    {
        ::core::ptr::write_volatile(
            (0x14034 as ::core::ffi::c_uint as *mut uint32_t),
            0 as uint32_t,
        );
        i = i.wrapping_add(1);
    }
    if i == 1000 as uint32_t {
        fm1_ble_rf_stat.spi_timeouts = fm1_ble_rf_stat.spi_timeouts.wrapping_add(1);
    }
    ::core::ptr::write_volatile((0x1402c as ::core::ffi::c_uint as *mut uint32_t), data);
    ::core::ptr::write_volatile(
        (0x14028 as ::core::ffi::c_uint as *mut uint32_t),
        0x10000 as uint32_t
            | (addr & 0xff as uint32_t) << 8 as ::core::ffi::c_int
            | cmd & 0xf as uint32_t,
    );
    i = 0 as uint32_t;
    while i < 5 as uint32_t {
        let fresh29 = (0x14028 as ::core::ffi::c_uint as *mut uint32_t);
        ::core::ptr::write_volatile(
            fresh29,
            (::core::ptr::read_volatile::<uint32_t>(fresh29 as *const uint32_t)
                as ::core::ffi::c_uint
                | 0x10 as ::core::ffi::c_uint) as uint32_t as uint32_t,
        );
        i = i.wrapping_add(1);
    }
    i = 0 as uint32_t;
    while i < 5 as uint32_t {
        let fresh30 = (0x14028 as ::core::ffi::c_uint as *mut uint32_t);
        ::core::ptr::write_volatile(
            fresh30,
            (::core::ptr::read_volatile::<uint32_t>(fresh30 as *const uint32_t)
                as ::core::ffi::c_uint
                & !(0x10 as ::core::ffi::c_uint)) as uint32_t as uint32_t,
        );
        i = i.wrapping_add(1);
    }
}
unsafe extern "C" fn fm1_rfc_rmw(mut a: uint32_t, mut mask: uint32_t, mut v: uint32_t) {
    ::core::ptr::write_volatile(
        (a as uintptr_t as *mut uint32_t),
        ::core::ptr::read_volatile(a as uintptr_t as *mut uint32_t) & !mask | v & mask,
    );
}
unsafe extern "C" fn fm1_rfc_bit(mut a: uint32_t, mut bit: uint32_t, mut on: uint32_t) {
    fm1_rfc_rmw(a, (1 as uint32_t) << bit, (on & 1 as uint32_t) << bit);
}
unsafe extern "C" fn fm1_rfc_us_since(mut t0: uint32_t) -> uint32_t {
    return fm1_ticks().wrapping_sub(t0).wrapping_div(24 as uint32_t);
}
unsafe extern "C" fn fm1_rfc_u32(mut p: *const uint8_t) -> uint32_t {
    return (*p.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
        | (*p.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_int)
            << 8 as ::core::ffi::c_int) as uint32_t
        | (*p.offset(2 as ::core::ffi::c_int as isize) as uint32_t) << 16 as ::core::ffi::c_int
        | (*p.offset(3 as ::core::ffi::c_int as isize) as uint32_t) << 24 as ::core::ffi::c_int;
}
unsafe extern "C" fn fm1_rfc_put32(mut p: *mut uint8_t, mut v: uint32_t) {
    *p.offset(0 as ::core::ffi::c_int as isize) = v as uint8_t;
    *p.offset(1 as ::core::ffi::c_int as isize) = (v >> 8 as ::core::ffi::c_int) as uint8_t;
    *p.offset(2 as ::core::ffi::c_int as isize) = (v >> 16 as ::core::ffi::c_int) as uint8_t;
    *p.offset(3 as ::core::ffi::c_int as isize) = (v >> 24 as ::core::ffi::c_int) as uint8_t;
}
unsafe extern "C" fn fm1_rfc_sext10(mut v: uint32_t) -> int32_t {
    v = (v as ::core::ffi::c_uint & 0x3ff as ::core::ffi::c_uint) as uint32_t;
    return if v & 0x200 as uint32_t != 0 {
        v as int32_t - 0x400 as int32_t
    } else {
        v as int32_t
    };
}
unsafe extern "C" fn fm1_rfc_get(mut sel: uint32_t) -> uint32_t {
    let mut i: uint32_t = 0;
    ::core::ptr::write_volatile(
        (0x11968 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t),
        ::core::ptr::read_volatile(0x11968 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t)
            & 0xfffffff as uint32_t
            | sel << 28 as ::core::ffi::c_int,
    );
    i = 0 as uint32_t;
    while i < 8 as uint32_t {
        ::core::ptr::write_volatile(
            (0x11978 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t),
            1 as uint32_t,
        );
        i = i.wrapping_add(1);
    }
    ::core::ptr::write_volatile(
        (0x11978 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t),
        0 as uint32_t,
    );
    return ::core::ptr::read_volatile(
        0x11978 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t,
    );
}
static mut fm1_rfc_en_tab: [uint16_t; 29] = [
    ((0 as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((23 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_A as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x4 as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((15 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_RX as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0xc as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((4 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_R as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0xc as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((5 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_R as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0xc as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((20 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_R as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x10 as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((12 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_A as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x10 as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((27 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_A as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x14 as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((11 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_A as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x14 as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((18 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_A as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x18 as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((0 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_A as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x18 as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((1 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_A as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x14 as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((26 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_A as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x8 as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((6 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_T as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x18 as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((19 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_T as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x1c as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((0 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_T as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x1c as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((4 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_T as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x20 as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((9 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_T as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x24 as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((5 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_T as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x24 as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((7 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_T as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x24 as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((8 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_T as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x24 as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((27 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_T as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x28 as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((12 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_T as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x28 as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((26 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_T as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x38 as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((26 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_R as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x38 as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((27 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_T as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x10 as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((13 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_TXC as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x2c as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((14 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_TXC as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x2c as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((11 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_RXC as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
    ((0x8 as ::core::ffi::c_int as ::core::ffi::c_uint >> 2 as ::core::ffi::c_int)
        << 8 as ::core::ffi::c_int
        | ((29 as ::core::ffi::c_int) << 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
        | FM1_RFC_F_RXC as ::core::ffi::c_int as ::core::ffi::c_uint) as uint16_t,
];
unsafe extern "C" fn fm1_rfc_en_set(mut mode: uint32_t) {
    let mut rx: uint32_t =
        (mode == 0 as uint32_t || mode > 5 as uint32_t) as ::core::ffi::c_int as uint32_t;
    let mut tx: uint32_t = (mode == 1 as uint32_t) as ::core::ffi::c_int as uint32_t;
    let mut txc: uint32_t = (mode == 2 as uint32_t) as ::core::ffi::c_int as uint32_t;
    let mut rxc: uint32_t = (mode == 3 as uint32_t) as ::core::ffi::c_int as uint32_t;
    let mut rxdc: uint32_t = (mode == 4 as uint32_t) as ::core::ffi::c_int as uint32_t;
    let mut i: uint32_t = 0;
    let mut e: uint32_t = 0;
    let mut f: [uint32_t; 6] = [0; 6];
    f[FM1_RFC_F_A as ::core::ffi::c_int as usize] = rxc | rx | txc | rxdc;
    f[FM1_RFC_F_RX as ::core::ffi::c_int as usize] = rx;
    f[FM1_RFC_F_R as ::core::ffi::c_int as usize] = rxc | rx | rxdc;
    f[FM1_RFC_F_T as ::core::ffi::c_int as usize] = rxc | tx | txc;
    f[FM1_RFC_F_TXC as ::core::ffi::c_int as usize] = txc;
    f[FM1_RFC_F_RXC as ::core::ffi::c_int as usize] = rxc;
    i = 0 as uint32_t;
    while i
        < (::core::mem::size_of::<[uint16_t; 29]>() as uint32_t)
            .wrapping_div(::core::mem::size_of::<uint16_t>() as uint32_t)
    {
        e = fm1_rfc_en_tab[i as usize] as uint32_t;
        fm1_rfc_bit(
            (0x11900 as uint32_t)
                .wrapping_add((4 as uint32_t).wrapping_mul(e >> 8 as ::core::ffi::c_int)),
            e >> 3 as ::core::ffi::c_int & 31 as uint32_t,
            f[(e & 7 as uint32_t) as usize],
        );
        i = i.wrapping_add(1);
    }
}
static mut fm1_rfc_vga: [[uint8_t; 4]; 42] = [
    [
        1 as ::core::ffi::c_int as uint8_t,
        0 as ::core::ffi::c_int as uint8_t,
        0x10 as ::core::ffi::c_int as uint8_t,
        0 as ::core::ffi::c_int as uint8_t,
    ],
    [
        1 as ::core::ffi::c_int as uint8_t,
        0 as ::core::ffi::c_int as uint8_t,
        0x11 as ::core::ffi::c_int as uint8_t,
        0 as ::core::ffi::c_int as uint8_t,
    ],
    [
        1 as ::core::ffi::c_int as uint8_t,
        0 as ::core::ffi::c_int as uint8_t,
        0x12 as ::core::ffi::c_int as uint8_t,
        0 as ::core::ffi::c_int as uint8_t,
    ],
    [
        1 as ::core::ffi::c_int as uint8_t,
        0 as ::core::ffi::c_int as uint8_t,
        0x13 as ::core::ffi::c_int as uint8_t,
        0 as ::core::ffi::c_int as uint8_t,
    ],
    [
        1 as ::core::ffi::c_int as uint8_t,
        0 as ::core::ffi::c_int as uint8_t,
        0x14 as ::core::ffi::c_int as uint8_t,
        0 as ::core::ffi::c_int as uint8_t,
    ],
    [
        1 as ::core::ffi::c_int as uint8_t,
        0 as ::core::ffi::c_int as uint8_t,
        0x15 as ::core::ffi::c_int as uint8_t,
        0 as ::core::ffi::c_int as uint8_t,
    ],
    [
        1 as ::core::ffi::c_int as uint8_t,
        0 as ::core::ffi::c_int as uint8_t,
        0x20 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
    ],
    [
        1 as ::core::ffi::c_int as uint8_t,
        0 as ::core::ffi::c_int as uint8_t,
        0x21 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
    ],
    [
        1 as ::core::ffi::c_int as uint8_t,
        0 as ::core::ffi::c_int as uint8_t,
        0x22 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
    ],
    [
        1 as ::core::ffi::c_int as uint8_t,
        0 as ::core::ffi::c_int as uint8_t,
        0x23 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
    ],
    [
        1 as ::core::ffi::c_int as uint8_t,
        0 as ::core::ffi::c_int as uint8_t,
        0x24 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
    ],
    [
        1 as ::core::ffi::c_int as uint8_t,
        0 as ::core::ffi::c_int as uint8_t,
        0x25 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
    ],
    [
        1 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        0x20 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
    ],
    [
        1 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        0x21 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
    ],
    [
        1 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        0x22 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
    ],
    [
        1 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        0x23 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
    ],
    [
        1 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        0x24 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
    ],
    [
        1 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        0x25 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
    ],
    [
        2 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        0x20 as ::core::ffi::c_int as uint8_t,
        3 as ::core::ffi::c_int as uint8_t,
    ],
    [
        2 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        0x21 as ::core::ffi::c_int as uint8_t,
        3 as ::core::ffi::c_int as uint8_t,
    ],
    [
        2 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        0x22 as ::core::ffi::c_int as uint8_t,
        3 as ::core::ffi::c_int as uint8_t,
    ],
    [
        2 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        0x23 as ::core::ffi::c_int as uint8_t,
        3 as ::core::ffi::c_int as uint8_t,
    ],
    [
        2 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        0x24 as ::core::ffi::c_int as uint8_t,
        3 as ::core::ffi::c_int as uint8_t,
    ],
    [
        2 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        0x25 as ::core::ffi::c_int as uint8_t,
        3 as ::core::ffi::c_int as uint8_t,
    ],
    [
        2 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        0x40 as ::core::ffi::c_int as uint8_t,
        4 as ::core::ffi::c_int as uint8_t,
    ],
    [
        2 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        0x41 as ::core::ffi::c_int as uint8_t,
        4 as ::core::ffi::c_int as uint8_t,
    ],
    [
        2 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        0x42 as ::core::ffi::c_int as uint8_t,
        4 as ::core::ffi::c_int as uint8_t,
    ],
    [
        2 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        0x43 as ::core::ffi::c_int as uint8_t,
        4 as ::core::ffi::c_int as uint8_t,
    ],
    [
        2 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        0x44 as ::core::ffi::c_int as uint8_t,
        4 as ::core::ffi::c_int as uint8_t,
    ],
    [
        2 as ::core::ffi::c_int as uint8_t,
        1 as ::core::ffi::c_int as uint8_t,
        0x45 as ::core::ffi::c_int as uint8_t,
        4 as ::core::ffi::c_int as uint8_t,
    ],
    [
        2 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
        0x40 as ::core::ffi::c_int as uint8_t,
        5 as ::core::ffi::c_int as uint8_t,
    ],
    [
        2 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
        0x41 as ::core::ffi::c_int as uint8_t,
        5 as ::core::ffi::c_int as uint8_t,
    ],
    [
        2 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
        0x42 as ::core::ffi::c_int as uint8_t,
        5 as ::core::ffi::c_int as uint8_t,
    ],
    [
        2 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
        0x43 as ::core::ffi::c_int as uint8_t,
        5 as ::core::ffi::c_int as uint8_t,
    ],
    [
        2 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
        0x44 as ::core::ffi::c_int as uint8_t,
        5 as ::core::ffi::c_int as uint8_t,
    ],
    [
        2 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
        0x45 as ::core::ffi::c_int as uint8_t,
        5 as ::core::ffi::c_int as uint8_t,
    ],
    [
        4 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
        0x40 as ::core::ffi::c_int as uint8_t,
        6 as ::core::ffi::c_int as uint8_t,
    ],
    [
        4 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
        0x41 as ::core::ffi::c_int as uint8_t,
        6 as ::core::ffi::c_int as uint8_t,
    ],
    [
        4 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
        0x42 as ::core::ffi::c_int as uint8_t,
        6 as ::core::ffi::c_int as uint8_t,
    ],
    [
        4 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
        0x43 as ::core::ffi::c_int as uint8_t,
        6 as ::core::ffi::c_int as uint8_t,
    ],
    [
        4 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
        0x44 as ::core::ffi::c_int as uint8_t,
        6 as ::core::ffi::c_int as uint8_t,
    ],
    [
        4 as ::core::ffi::c_int as uint8_t,
        2 as ::core::ffi::c_int as uint8_t,
        0x45 as ::core::ffi::c_int as uint8_t,
        6 as ::core::ffi::c_int as uint8_t,
    ],
];
unsafe extern "C" fn fm1_rfc_vga_gain(mut g: uint32_t) {
    let mut v: *const uint8_t = &raw const *(&raw const fm1_rfc_vga as *const [uint8_t; 4]).offset(
        (if g < 42 as uint32_t {
            g
        } else {
            41 as uint32_t
        }) as isize,
    ) as *const uint8_t;
    fm1_rfc_bit(
        0x11910 as uint32_t,
        22 as uint32_t,
        *v.offset(0 as ::core::ffi::c_int as isize) as uint32_t,
    );
    fm1_rfc_bit(
        0x11910 as uint32_t,
        23 as uint32_t,
        (*v.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
            >> 1 as ::core::ffi::c_int) as uint32_t,
    );
    fm1_rfc_bit(
        0x11910 as uint32_t,
        24 as uint32_t,
        (*v.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
            >> 2 as ::core::ffi::c_int) as uint32_t,
    );
    fm1_rfc_bit(
        0x11910 as uint32_t,
        25 as uint32_t,
        *v.offset(1 as ::core::ffi::c_int as isize) as uint32_t,
    );
    fm1_rfc_bit(
        0x11910 as uint32_t,
        26 as uint32_t,
        (*v.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
            >> 1 as ::core::ffi::c_int) as uint32_t,
    );
    fm1_rfc_rmw(
        0x11914 as uint32_t,
        (7 as uint32_t) << 15 as ::core::ffi::c_int,
        (*v.offset(2 as ::core::ffi::c_int as isize) as uint32_t) << 15 as ::core::ffi::c_int,
    );
    fm1_rfc_bit(
        0x11914 as uint32_t,
        12 as uint32_t,
        (*v.offset(2 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
            >> 4 as ::core::ffi::c_int) as uint32_t,
    );
    fm1_rfc_bit(
        0x11914 as uint32_t,
        13 as uint32_t,
        (*v.offset(2 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
            >> 5 as ::core::ffi::c_int) as uint32_t,
    );
    fm1_rfc_bit(
        0x11914 as uint32_t,
        14 as uint32_t,
        (*v.offset(2 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
            >> 6 as ::core::ffi::c_int) as uint32_t,
    );
    fm1_rfc_rmw(
        0x11914 as uint32_t,
        (7 as uint32_t) << 5 as ::core::ffi::c_int,
        (*v.offset(3 as ::core::ffi::c_int as isize) as uint32_t) << 5 as ::core::ffi::c_int,
    );
}
unsafe extern "C" fn fm1_rfc_hp_open() {
    fm1_rfc_rmw(0x11914 as uint32_t, 7 as uint32_t, 1 as uint32_t);
    let fresh31 = (0x11914 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh31,
        (::core::ptr::read_volatile::<uint32_t>(fresh31 as *const uint32_t) as ::core::ffi::c_uint
            | (1 as ::core::ffi::c_uint) << 3 as ::core::ffi::c_int) as uint32_t
            as uint32_t,
    );
    let fresh32 = (0x11914 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh32,
        (::core::ptr::read_volatile::<uint32_t>(fresh32 as *const uint32_t) as ::core::ffi::c_uint
            | (1 as ::core::ffi::c_uint) << 4 as ::core::ffi::c_int) as uint32_t
            as uint32_t,
    );
}
unsafe extern "C" fn fm1_rfc_hp_close() {
    let fresh33 = (0x11914 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh33,
        (::core::ptr::read_volatile::<uint32_t>(fresh33 as *const uint32_t) as ::core::ffi::c_uint
            & !(7 as ::core::ffi::c_uint)) as uint32_t as uint32_t,
    );
    let fresh34 = (0x11914 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh34,
        (::core::ptr::read_volatile::<uint32_t>(fresh34 as *const uint32_t) as ::core::ffi::c_uint
            & !((1 as ::core::ffi::c_uint) << 3 as ::core::ffi::c_int)) as uint32_t
            as uint32_t,
    );
    let fresh35 = (0x11914 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh35,
        (::core::ptr::read_volatile::<uint32_t>(fresh35 as *const uint32_t) as ::core::ffi::c_uint
            & !((1 as ::core::ffi::c_uint) << 4 as ::core::ffi::c_int)) as uint32_t
            as uint32_t,
    );
}
unsafe extern "C" fn fm1_rfc_cal_att(mut t: uint32_t) {
    let fresh36 = (0x11920 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh36,
        (::core::ptr::read_volatile::<uint32_t>(fresh36 as *const uint32_t) as ::core::ffi::c_uint
            & !((1 as ::core::ffi::c_uint) << 20 as ::core::ffi::c_int)) as uint32_t
            as uint32_t,
    );
    let fresh37 = (0x11920 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh37,
        (::core::ptr::read_volatile::<uint32_t>(fresh37 as *const uint32_t) as ::core::ffi::c_uint
            | (1 as ::core::ffi::c_uint) << 21 as ::core::ffi::c_int) as uint32_t
            as uint32_t,
    );
    if t == 1 as uint32_t {
        let fresh38 = (0x11920 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
        ::core::ptr::write_volatile(
            fresh38,
            (::core::ptr::read_volatile::<uint32_t>(fresh38 as *const uint32_t)
                as ::core::ffi::c_uint
                & !((1 as ::core::ffi::c_uint) << 22 as ::core::ffi::c_int)) as uint32_t
                as uint32_t,
        );
        let fresh39 = (0x11920 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
        ::core::ptr::write_volatile(
            fresh39,
            (::core::ptr::read_volatile::<uint32_t>(fresh39 as *const uint32_t)
                as ::core::ffi::c_uint
                | (1 as ::core::ffi::c_uint) << 23 as ::core::ffi::c_int) as uint32_t
                as uint32_t,
        );
    } else {
        let fresh40 = (0x11920 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
        ::core::ptr::write_volatile(
            fresh40,
            (::core::ptr::read_volatile::<uint32_t>(fresh40 as *const uint32_t)
                as ::core::ffi::c_uint
                | (1 as ::core::ffi::c_uint) << 22 as ::core::ffi::c_int) as uint32_t
                as uint32_t,
        );
        let fresh41 = (0x11920 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
        ::core::ptr::write_volatile(
            fresh41,
            (::core::ptr::read_volatile::<uint32_t>(fresh41 as *const uint32_t)
                as ::core::ffi::c_uint
                & !((1 as ::core::ffi::c_uint) << 23 as ::core::ffi::c_int)) as uint32_t
                as uint32_t,
        );
    }
    fm1_rfc_rmw(
        0x11924 as uint32_t,
        (7 as uint32_t) << 28 as ::core::ffi::c_int,
        (5 as uint32_t) << 28 as ::core::ffi::c_int,
    );
    let fresh42 = (0x11928 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh42,
        (::core::ptr::read_volatile::<uint32_t>(fresh42 as *const uint32_t) as ::core::ffi::c_uint
            | (3 as ::core::ffi::c_uint) << 13 as ::core::ffi::c_int) as uint32_t
            as uint32_t,
    );
    fm1_rfc_rmw(
        0x11928 as uint32_t,
        (3 as uint32_t) << 27 as ::core::ffi::c_int,
        (if t == 1 as uint32_t {
            3 as uint32_t
        } else {
            1 as uint32_t
        }) << 27 as ::core::ffi::c_int,
    );
    fm1_rfc_rmw(
        0x11910 as uint32_t,
        (0xf as uint32_t) << 8 as ::core::ffi::c_int,
        (9 as uint32_t) << 8 as ::core::ffi::c_int,
    );
}
unsafe extern "C" fn fm1_rfc_fbds(mut fbds: uint32_t) {
    fm1_rfc_rmw(
        0x1193c as uint32_t,
        (0xff as uint32_t) << 5 as ::core::ffi::c_int,
        fbds << 5 as ::core::ffi::c_int,
    );
}
unsafe extern "C" fn fm1_rfc_cap(mut cap: uint32_t) {
    fm1_rfc_rmw(
        0x11938 as uint32_t,
        (0x7f as uint32_t) << 19 as ::core::ffi::c_int,
        (cap & 0x7f as uint32_t) << 19 as ::core::ffi::c_int,
    );
}
unsafe extern "C" fn fm1_rfc_rn_en() {
    let fresh43 = (0x11938 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh43,
        (::core::ptr::read_volatile::<uint32_t>(fresh43 as *const uint32_t) as ::core::ffi::c_uint
            & !((1 as ::core::ffi::c_uint) << 16 as ::core::ffi::c_int)) as uint32_t
            as uint32_t,
    );
    let fresh44 = (0x11938 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh44,
        (::core::ptr::read_volatile::<uint32_t>(fresh44 as *const uint32_t) as ::core::ffi::c_uint
            & !((1 as ::core::ffi::c_uint) << 18 as ::core::ffi::c_int)) as uint32_t
            as uint32_t,
    );
    let fresh45 = (0x11934 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh45,
        (::core::ptr::read_volatile::<uint32_t>(fresh45 as *const uint32_t) as ::core::ffi::c_uint
            & !((1 as ::core::ffi::c_uint) << 24 as ::core::ffi::c_int)) as uint32_t
            as uint32_t,
    );
    fm1_delay_us(5 as uint32_t);
    let fresh46 = (0x11938 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh46,
        (::core::ptr::read_volatile::<uint32_t>(fresh46 as *const uint32_t) as ::core::ffi::c_uint
            | (1 as ::core::ffi::c_uint) << 16 as ::core::ffi::c_int) as uint32_t
            as uint32_t,
    );
    fm1_delay_us(5 as uint32_t);
    let fresh47 = (0x11934 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh47,
        (::core::ptr::read_volatile::<uint32_t>(fresh47 as *const uint32_t) as ::core::ffi::c_uint
            | (1 as ::core::ffi::c_uint) << 24 as ::core::ffi::c_int) as uint32_t
            as uint32_t,
    );
    let fresh48 = (0x11938 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh48,
        (::core::ptr::read_volatile::<uint32_t>(fresh48 as *const uint32_t) as ::core::ffi::c_uint
            | (1 as ::core::ffi::c_uint) << 18 as ::core::ffi::c_int) as uint32_t
            as uint32_t,
    );
    fm1_delay_us(100 as uint32_t);
}
unsafe extern "C" fn fm1_rfc_vc_res() -> uint32_t {
    let mut r: uint32_t = fm1_rfc_get(1 as uint32_t);
    return r >> 18 as ::core::ffi::c_int & 1 as uint32_t
        | r >> 16 as ::core::ffi::c_int & 2 as uint32_t;
}
unsafe extern "C" fn fm1_rfc_vc_det(mut on: uint32_t) {
    fm1_rfc_bit(0x11940 as uint32_t, 24 as uint32_t, on);
}
unsafe extern "C" fn fm1_rfc_midbank(mut c: *mut fm1_rf_cal) -> uint32_t {
    let mut mid: uint32_t = 0;
    let mut m: uint32_t = 0;
    let mut l: uint32_t = 0;
    let mut h: uint32_t = 0;
    fm1_rfc_fbds(73 as uint32_t);
    mid = 7 as uint32_t;
    while mid < 120 as uint32_t {
        fm1_rfc_cap(mid);
        fm1_rfc_rn_en();
        m = fm1_rfc_vc_res();
        fm1_rfc_cap(mid.wrapping_sub(7 as uint32_t));
        fm1_rfc_rn_en();
        l = fm1_rfc_vc_res();
        fm1_rfc_cap(mid.wrapping_add(8 as uint32_t));
        fm1_rfc_rn_en();
        h = fm1_rfc_vc_res();
        if h != m || l != m {
            (*c).mid = mid as uint8_t;
            (*c).mid_found = 1 as uint8_t;
            return mid | 15 as uint32_t;
        }
        mid = (mid as ::core::ffi::c_uint).wrapping_add(16 as ::core::ffi::c_uint) as uint32_t
            as uint32_t;
    }
    (*c).mid = 0 as uint8_t;
    (*c).mid_found = 0 as uint8_t;
    return 63 as uint32_t;
}
unsafe extern "C" fn fm1_rf_cal_bank(mut c: *const fm1_rf_cal, mut fbds: uint32_t) -> uint32_t {
    let mut i: uint32_t = 0;
    let mut f: uint32_t = fbds & 0xff as uint32_t;
    i = 1 as uint32_t;
    while i < 48 as uint32_t {
        if (*c).limit[i as usize] as uint32_t > f {
            return ((*c).limit[47 as ::core::ffi::c_int as usize] as uint32_t)
                .wrapping_sub(i.wrapping_sub(1 as uint32_t)) as uint8_t
                as uint32_t;
        }
        i = i.wrapping_add(1);
    }
    return ((*c).limit[47 as ::core::ffi::c_int as usize] as ::core::ffi::c_uint)
        .wrapping_sub(47 as ::core::ffi::c_uint) as uint8_t as uint32_t;
}
unsafe extern "C" fn fm1_rf_cal_scan(mut c: *mut fm1_rf_cal) -> ::core::ffi::c_int {
    let mut t0: uint32_t = fm1_ticks();
    let mut top: uint32_t = 0;
    let mut prev_h: uint32_t = 73 as uint32_t;
    let mut lo: uint32_t = 73 as uint32_t;
    let mut cur_lo: uint32_t = 0;
    let mut h: uint32_t = 0;
    let mut f: uint32_t = 0;
    let mut r: uint32_t = 0;
    let mut i: uint32_t = 0;
    fm1_rfc_vc_det(1 as uint32_t);
    top = fm1_rfc_midbank(c);
    (*c).top = top as uint8_t;
    (*c).limit[47 as ::core::ffi::c_int as usize] = top as uint8_t;
    i = 0 as uint32_t;
    while i < 47 as uint32_t {
        fm1_rfc_cap(top.wrapping_sub(i) & 0xff as uint32_t);
        cur_lo = lo;
        f = cur_lo;
        loop {
            fm1_rfc_fbds(f);
            fm1_rfc_rn_en();
            r = fm1_rfc_vc_res();
            if r == 1 as uint32_t {
                h = f;
                break;
            } else {
                if r == 2 as uint32_t {
                    cur_lo = f;
                }
                if f.wrapping_add(1 as uint32_t) > 171 as uint32_t {
                    h = 171 as uint32_t;
                    break;
                } else {
                    f = f.wrapping_add(1);
                }
            }
        }
        (*c).limit[i as usize] = prev_h
            .wrapping_add(cur_lo)
            .wrapping_sub(3 as uint32_t)
            .wrapping_div(2 as uint32_t) as uint8_t;
        prev_h = h;
        lo = cur_lo;
        i = i.wrapping_add(1);
    }
    fm1_rfc_fbds(121 as uint32_t);
    (*c).bank121 = fm1_rf_cal_bank(c, 121 as uint32_t) as uint8_t;
    fm1_rfc_cap((*c).bank121 as uint32_t);
    fm1_rfc_vc_det(0 as uint32_t);
    (*c).us_scan = fm1_rfc_us_since(t0);
    return if (*c).mid_found as ::core::ffi::c_int != 0 {
        FM1_RF_CAL_OK as ::core::ffi::c_int
    } else {
        FM1_RF_CAL_E_MIDBANK as ::core::ffi::c_int
    };
}
unsafe extern "C" fn fm1_rfc_phy_rst() {
    ::core::ptr::write_volatile(
        (0x31004 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t),
        12 as uint32_t,
    );
    fm1_bbp(0x16 as uint32_t, 0 as uint32_t, 0 as uint32_t);
    fm1_bbp(0x15 as uint32_t, 0x31 as uint32_t, 0 as uint32_t);
    fm1_bbp(0x15 as uint32_t, 0x30 as uint32_t, 0 as uint32_t);
    fm1_bbp(0x19 as uint32_t, 0 as uint32_t, 0 as uint32_t);
}
unsafe extern "C" fn fm1_rfc_loop_test() {
    fm1_rfc_phy_rst();
    ::core::ptr::write_volatile(
        (0x31004 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t),
        12 as uint32_t,
    );
    fm1_bbp(0x19 as uint32_t, 0x18 as uint32_t, 0 as uint32_t);
}
unsafe extern "C" fn fm1_rfc_cca_for_trim() {
    fm1_bbp_win_wr(
        0 as uint32_t,
        0x40 as uint32_t,
        fm1_bbp_win_rd(0 as uint32_t, 0x40 as uint32_t) & 0x7f as uint32_t,
    );
    fm1_bbp_win_wr(
        0 as uint32_t,
        0x41 as uint32_t,
        fm1_bbp_win_rd(0 as uint32_t, 0x41 as uint32_t) & 0x7f as uint32_t,
    );
    fm1_bbp_win_wr(0 as uint32_t, 0x28 as uint32_t, 0 as uint32_t);
    fm1_bbp_win_wr(0 as uint32_t, 0x27 as uint32_t, 5 as uint32_t);
    fm1_bbp(
        0x4 as uint32_t,
        fm1_bbp(0x4 as uint32_t, 0 as uint32_t, 1 as uint32_t) & !(0x18 as uint32_t),
        0 as uint32_t,
    );
}
unsafe extern "C" fn fm1_rfc_dem(mut c: *mut fm1_rf_cal, mut sel: uint32_t) -> int32_t {
    let mut t0: uint32_t = 0;
    let mut a: uint32_t = 0;
    let mut b: uint32_t = 0;
    let mut hi: uint32_t = 0;
    let mut mid: uint32_t = 0;
    let mut i: int32_t = 0;
    let mut q: int32_t = 0;
    (*c).dem_reads = (*c).dem_reads.wrapping_add(1);
    fm1_bbp_win_wr(3 as uint32_t, 0x15 as uint32_t, 1 as uint32_t);
    fm1_bbp_win_wr(3 as uint32_t, 0x16 as uint32_t, 1 as uint32_t);
    fm1_bbp_win_wr(3 as uint32_t, 0x15 as uint32_t, 3 as uint32_t);
    fm1_bbp_win_wr(3 as uint32_t, 0x16 as uint32_t, 3 as uint32_t);
    t0 = fm1_ticks();
    while fm1_bbp_win_rd(3 as uint32_t, 0x8d as uint32_t) & 3 as uint32_t != 0 {
        if fm1_ticks().wrapping_sub(t0) > (5000 as uint32_t).wrapping_mul(24 as uint32_t) {
            (*c).to_dem = (*c).to_dem.wrapping_add(1);
            (*c).abort = 1 as uint8_t;
            return 0 as int32_t;
        }
    }
    if sel == 1 as uint32_t || sel == 2 as uint32_t {
        a = (if sel == 1 as uint32_t {
            0x81 as ::core::ffi::c_uint
        } else {
            0x8a as ::core::ffi::c_uint
        }) as uint32_t;
        hi = fm1_bbp_win_rd(3 as uint32_t, a);
        mid = fm1_bbp_win_rd(3 as uint32_t, a.wrapping_add(1 as uint32_t));
        b = fm1_bbp_win_rd(3 as uint32_t, a.wrapping_add(2 as uint32_t));
        return (hi << 24 as ::core::ffi::c_int
            | mid << 16 as ::core::ffi::c_int
            | b << 8 as ::core::ffi::c_int) as int32_t
            / 256 as int32_t;
    }
    a = (if sel == 0 as uint32_t || sel == 3 as uint32_t {
        0x81 as ::core::ffi::c_uint
    } else {
        0x87 as ::core::ffi::c_uint
    }) as uint32_t;
    b = (if sel == 0 as uint32_t || sel == 3 as uint32_t {
        0x84 as ::core::ffi::c_uint
    } else {
        0x8a as ::core::ffi::c_uint
    }) as uint32_t;
    hi = fm1_bbp_win_rd(3 as uint32_t, a);
    i = (hi << 8 as ::core::ffi::c_int
        | fm1_bbp_win_rd(3 as uint32_t, a.wrapping_add(1 as uint32_t))) as int16_t
        as int32_t;
    hi = fm1_bbp_win_rd(3 as uint32_t, b);
    q = (hi << 8 as ::core::ffi::c_int
        | fm1_bbp_win_rd(3 as uint32_t, b.wrapping_add(1 as uint32_t))) as int16_t
        as int32_t;
    return ((i * i) as uint32_t).wrapping_add((q * q) as uint32_t) as int32_t;
}
unsafe extern "C" fn fm1_rfc_adc_peak() -> uint32_t {
    let mut p: uint32_t = 0;
    fm1_bbp_win_wr(3 as uint32_t, 0x17 as uint32_t, 0x82 as uint32_t);
    fm1_delay_us(1000 as uint32_t);
    p = fm1_bbp_win_rd(3 as uint32_t, 0x80 as uint32_t);
    fm1_bbp_win_wr(3 as uint32_t, 0x17 as uint32_t, 2 as uint32_t);
    return p;
}
unsafe extern "C" fn fm1_rfc_adc_pp_tune() -> uint32_t {
    let mut g: uint32_t = 0 as uint32_t;
    let mut p: uint32_t = 0;
    fm1_rfc_vga_gain(0 as uint32_t);
    fm1_rfc_adc_peak();
    p = fm1_rfc_adc_peak();
    while p <= 47 as uint32_t && g <= 35 as uint32_t {
        g = g.wrapping_add(1);
        fm1_rfc_vga_gain(g);
        fm1_rfc_adc_peak();
        p = fm1_rfc_adc_peak();
    }
    fm1_rfc_vga_gain(g);
    return g;
}
unsafe extern "C" fn fm1_rfc_txlo_i(mut v: uint32_t) {
    fm1_rfc_rmw(
        0x1191c as uint32_t,
        (0x7f as uint32_t) << 8 as ::core::ffi::c_int,
        (v & 0x7f as uint32_t) << 8 as ::core::ffi::c_int,
    );
}
unsafe extern "C" fn fm1_rfc_txlo_q(mut v: uint32_t) {
    fm1_rfc_rmw(0x11920 as uint32_t, 0x7f as uint32_t, v & 0x7f as uint32_t);
}
unsafe extern "C" fn fm1_rfc_anl_rxdc(
    mut shift: uint32_t,
    mut sbit: uint32_t,
    mut dc: int32_t,
) -> uint32_t {
    let mut d: int16_t = dc as int16_t;
    if d as ::core::ffi::c_int >= 0 as ::core::ffi::c_int {
        fm1_rfc_rmw(
            0x11908 as uint32_t,
            (0x1ff as uint32_t) << shift,
            (d as uint32_t) << shift,
        );
        let fresh49 = (0x11908 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
        ::core::ptr::write_volatile(
            fresh49,
            (::core::ptr::read_volatile::<uint32_t>(fresh49 as *const uint32_t)
                as ::core::ffi::c_uint
                | (1 as ::core::ffi::c_uint) << sbit) as uint32_t as uint32_t,
        );
        return (d as ::core::ffi::c_int | 0x200 as ::core::ffi::c_int) as uint16_t as uint32_t;
    }
    fm1_rfc_rmw(
        0x11908 as uint32_t,
        (0x1ff as uint32_t) << shift,
        (-(d as ::core::ffi::c_int) as uint32_t) << shift,
    );
    let fresh50 = (0x11908 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh50,
        (::core::ptr::read_volatile::<uint32_t>(fresh50 as *const uint32_t) as ::core::ffi::c_uint
            & !((1 as ::core::ffi::c_uint) << sbit)) as uint32_t as uint32_t,
    );
    return -(d as ::core::ffi::c_int) as uint16_t as uint32_t;
}
unsafe extern "C" fn fm1_rfc_tx_set(mut c: *mut fm1_rf_cal, mut k: uint32_t, mut v: int32_t) {
    let mut e: uint32_t = if k < 4 as uint32_t {
        0x61 as uint32_t
    } else {
        0x62 as uint32_t
    };
    let mut s: uint32_t = (2 as uint32_t).wrapping_mul(k & 3 as uint32_t);
    let mut u: uint32_t = v as uint32_t;
    let mut r: uint32_t = 0;
    fm1_bbp_win_wr(
        2 as uint32_t,
        (0x4 as uint32_t).wrapping_add(k),
        u >> 2 as ::core::ffi::c_int & 0xff as uint32_t,
    );
    r = fm1_bbp_win_rd(2 as uint32_t, e);
    fm1_bbp_win_wr(
        2 as uint32_t,
        e,
        r & !((3 as uint32_t) << s) | (u & 3 as uint32_t) << s,
    );
    (*c).tx[k as usize] = v;
}
unsafe extern "C" fn fm1_rfc_rx_tune(mut c: *mut fm1_rf_cal) -> ::core::ffi::c_int {
    static mut code: [uint16_t; 3] = [
        0x1fc as ::core::ffi::c_int as uint16_t,
        0x122 as ::core::ffi::c_int as uint16_t,
        0xa0 as ::core::ffi::c_int as uint16_t,
    ];
    let mut k: uint32_t = 0;
    let mut t0: uint32_t = 0;
    let mut r6: uint32_t = 0;
    let mut r10: uint32_t = 0;
    let mut r20: uint32_t = 0;
    fm1_rfc_rmw(
        0x11904 as uint32_t,
        (0xf as uint32_t) << 8 as ::core::ffi::c_int,
        (8 as uint32_t) << 8 as ::core::ffi::c_int,
    );
    let fresh51 = (0x11950 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh51,
        (::core::ptr::read_volatile::<uint32_t>(fresh51 as *const uint32_t) as ::core::ffi::c_uint
            | (1 as ::core::ffi::c_uint) << 27 as ::core::ffi::c_int) as uint32_t
            as uint32_t,
    );
    k = 0 as uint32_t;
    while k < 3 as uint32_t {
        fm1_rfc_rmw(
            0x11968 as uint32_t,
            0x3fe as uint32_t,
            code[k as usize] as uint32_t,
        );
        fm1_rfc_rmw(
            0x11968 as uint32_t,
            (0x7f as uint32_t) << 11 as ::core::ffi::c_int,
            (15 as uint32_t) << 11 as ::core::ffi::c_int,
        );
        let fresh52 = (0x11968 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
        ::core::ptr::write_volatile(
            fresh52,
            (::core::ptr::read_volatile::<uint32_t>(fresh52 as *const uint32_t)
                as ::core::ffi::c_uint
                & !((0x1f as ::core::ffi::c_uint) << 18 as ::core::ffi::c_int))
                as uint32_t as uint32_t,
        );
        let fresh53 = (0x11968 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
        ::core::ptr::write_volatile(
            fresh53,
            (::core::ptr::read_volatile::<uint32_t>(fresh53 as *const uint32_t)
                as ::core::ffi::c_uint
                & !((1 as ::core::ffi::c_uint) << 23 as ::core::ffi::c_int)) as uint32_t
                as uint32_t,
        );
        let fresh54 = (0x11968 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
        ::core::ptr::write_volatile(
            fresh54,
            (::core::ptr::read_volatile::<uint32_t>(fresh54 as *const uint32_t)
                as ::core::ffi::c_uint
                | 1 as ::core::ffi::c_uint) as uint32_t as uint32_t,
        );
        t0 = fm1_ticks();
        while fm1_rfc_get(1 as uint32_t) & 0x20 as uint32_t == 0 {
            if fm1_ticks().wrapping_sub(t0) > (5000 as uint32_t).wrapping_mul(24 as uint32_t) {
                (*c).to_filter = (*c).to_filter.wrapping_add(1);
                let fresh55 = (0x11968 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
                ::core::ptr::write_volatile(
                    fresh55,
                    (::core::ptr::read_volatile::<uint32_t>(fresh55 as *const uint32_t)
                        as ::core::ffi::c_uint
                        & !(1 as ::core::ffi::c_uint)) as uint32_t as uint32_t,
                );
                let fresh56 = (0x11950 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
                ::core::ptr::write_volatile(
                    fresh56,
                    (::core::ptr::read_volatile::<uint32_t>(fresh56 as *const uint32_t)
                        as ::core::ffi::c_uint
                        & !((1 as ::core::ffi::c_uint) << 27 as ::core::ffi::c_int))
                        as uint32_t as uint32_t,
                );
                return FM1_RF_CAL_E_FILTER as ::core::ffi::c_int;
            }
        }
        (*c).flt[k as usize] = (fm1_rfc_get(1 as uint32_t) >> 8 as ::core::ffi::c_int) as uint8_t;
        let fresh57 = (0x11968 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
        ::core::ptr::write_volatile(
            fresh57,
            (::core::ptr::read_volatile::<uint32_t>(fresh57 as *const uint32_t)
                as ::core::ffi::c_uint
                & !(1 as ::core::ffi::c_uint)) as uint32_t as uint32_t,
        );
        k = k.wrapping_add(1);
    }
    r6 = (*c).flt[0 as ::core::ffi::c_int as usize] as uint32_t;
    r10 = (*c).flt[1 as ::core::ffi::c_int as usize] as uint32_t;
    r20 = (*c).flt[2 as ::core::ffi::c_int as usize] as uint32_t;
    let fresh58 = (0x11950 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh58,
        (::core::ptr::read_volatile::<uint32_t>(fresh58 as *const uint32_t) as ::core::ffi::c_uint
            & !((1 as ::core::ffi::c_uint) << 27 as ::core::ffi::c_int)) as uint32_t
            as uint32_t,
    );
    fm1_rfc_rmw(
        0x11920 as uint32_t,
        (0xff as uint32_t) << 10 as ::core::ffi::c_int,
        r10 << 10 as ::core::ffi::c_int,
    );
    fm1_rfc_rmw(
        0x11910 as uint32_t,
        (0xff as uint32_t) << 14 as ::core::ffi::c_int,
        r10 << 14 as ::core::ffi::c_int,
    );
    let fresh59 = (0x1195c as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh59,
        (::core::ptr::read_volatile::<uint32_t>(fresh59 as *const uint32_t) as ::core::ffi::c_uint
            | 0xff as ::core::ffi::c_uint) as uint32_t as uint32_t,
    );
    fm1_rfc_rmw(
        0x1195c as uint32_t,
        (0xff as uint32_t) << 8 as ::core::ffi::c_int,
        r6 << 8 as ::core::ffi::c_int,
    );
    fm1_rfc_rmw(
        0x1195c as uint32_t,
        (0xff as uint32_t) << 16 as ::core::ffi::c_int,
        r10 << 16 as ::core::ffi::c_int,
    );
    fm1_rfc_rmw(
        0x1195c as uint32_t,
        (0xff as uint32_t) << 24 as ::core::ffi::c_int,
        r20 << 24 as ::core::ffi::c_int,
    );
    let fresh60 = (0x11960 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh60,
        (::core::ptr::read_volatile::<uint32_t>(fresh60 as *const uint32_t) as ::core::ffi::c_uint
            | 0xff as ::core::ffi::c_uint) as uint32_t as uint32_t,
    );
    fm1_rfc_rmw(
        0x11960 as uint32_t,
        (0xff as uint32_t) << 8 as ::core::ffi::c_int,
        r6 << 8 as ::core::ffi::c_int,
    );
    fm1_rfc_rmw(
        0x11960 as uint32_t,
        (0xff as uint32_t) << 16 as ::core::ffi::c_int,
        r10 << 16 as ::core::ffi::c_int,
    );
    fm1_rfc_rmw(
        0x11960 as uint32_t,
        (0xff as uint32_t) << 24 as ::core::ffi::c_int,
        r20 << 24 as ::core::ffi::c_int,
    );
    return FM1_RF_CAL_OK as ::core::ffi::c_int;
}
unsafe extern "C" fn fm1_rfc_txlo_search(
    mut c: *mut fm1_rf_cal,
    mut set: Option<unsafe extern "C" fn(uint32_t) -> ()>,
) -> int32_t {
    let mut best: int32_t = 0;
    let mut m: int32_t = 0;
    let mut i: uint32_t = 0;
    let mut b: uint32_t = 64 as uint32_t;
    set.expect("non-null function pointer")(64 as uint32_t);
    best = fm1_rfc_dem(c, 0 as uint32_t);
    i = 0 as uint32_t;
    while i < 128 as uint32_t && (*c).abort == 0 {
        set.expect("non-null function pointer")(i);
        m = fm1_rfc_dem(c, 0 as uint32_t);
        if m < best {
            best = m;
            b = i;
        }
        i = i.wrapping_add(1);
    }
    if (*c).abort != 0 {
        return -(1 as int32_t);
    }
    set.expect("non-null function pointer")(b);
    return b as int32_t;
}
unsafe extern "C" fn fm1_rfc_tx_neutral(mut c: *mut fm1_rf_cal) {
    fm1_rfc_tx_set(
        c,
        FM1_RFC_TX_IG as ::core::ffi::c_int as uint32_t,
        1023 as int32_t,
    );
    fm1_rfc_tx_set(
        c,
        FM1_RFC_TX_QG as ::core::ffi::c_int as uint32_t,
        1023 as int32_t,
    );
    fm1_rfc_tx_set(
        c,
        FM1_RFC_TX_IP as ::core::ffi::c_int as uint32_t,
        0 as int32_t,
    );
    fm1_rfc_tx_set(
        c,
        FM1_RFC_TX_QP as ::core::ffi::c_int as uint32_t,
        0 as int32_t,
    );
    fm1_rfc_tx_set(
        c,
        FM1_RFC_TX_IDC as ::core::ffi::c_int as uint32_t,
        0 as int32_t,
    );
    fm1_rfc_tx_set(
        c,
        FM1_RFC_TX_QDC as ::core::ffi::c_int as uint32_t,
        0 as int32_t,
    );
}
unsafe extern "C" fn fm1_rfc_txiq_tune(mut c: *mut fm1_rf_cal) -> ::core::ffi::c_int {
    let mut t0: uint32_t = fm1_ticks();
    let mut r: int32_t = 0;
    fm1_rfc_phy_rst();
    fm1_bbp_win_wr(0 as uint32_t, 0x15 as uint32_t, 0 as uint32_t);
    fm1_bbp_win_wr(0 as uint32_t, 0x14 as uint32_t, 0 as uint32_t);
    fm1_rfc_cca_for_trim();
    fm1_rfc_loop_test();
    fm1_bbp_win_wr(2 as uint32_t, 0 as uint32_t, 3 as uint32_t);
    fm1_bbp_win_wr(2 as uint32_t, 0x5f as uint32_t, 16 as uint32_t);
    fm1_bbp_win_wr(2 as uint32_t, 0x1 as uint32_t, 20 as uint32_t);
    fm1_bbp_win_wr(2 as uint32_t, 0x2 as uint32_t, 0 as uint32_t);
    fm1_bbp_win_wr(2 as uint32_t, 0x3 as uint32_t, 0 as uint32_t);
    fm1_bbp_win_wr(3 as uint32_t, 0 as uint32_t, 62 as uint32_t);
    fm1_bbp_win_wr(3 as uint32_t, 0x13 as uint32_t, 30 as uint32_t);
    fm1_bbp_win_wr(3 as uint32_t, 0x14 as uint32_t, 56 as uint32_t);
    fm1_bbp_win_wr(3 as uint32_t, 0x14 as uint32_t, 52 as uint32_t);
    fm1_rfc_tx_neutral(c);
    fm1_rfc_txlo_i(64 as uint32_t);
    fm1_rfc_txlo_q(64 as uint32_t);
    fm1_rfc_adc_pp_tune();
    (*c).abort = 0 as uint8_t;
    r = fm1_rfc_txlo_search(
        c,
        Some(fm1_rfc_txlo_i as unsafe extern "C" fn(uint32_t) -> ()),
    );
    if r >= 0 as int32_t {
        (*c).txlo_i = r as uint8_t;
        r = fm1_rfc_txlo_search(
            c,
            Some(fm1_rfc_txlo_q as unsafe extern "C" fn(uint32_t) -> ()),
        );
        (*c).txlo_q = r as uint8_t;
    }
    (*c).us_txlo = fm1_rfc_us_since(t0);
    if r < 0 as int32_t {
        fm1_rfc_txlo_i(64 as uint32_t);
        fm1_rfc_txlo_q(64 as uint32_t);
        (*c).txlo_q = 64 as uint8_t;
        (*c).txlo_i = (*c).txlo_q;
        return FM1_RF_CAL_E_TXLO as ::core::ffi::c_int;
    }
    return FM1_RF_CAL_OK as ::core::ffi::c_int;
}
unsafe extern "C" fn fm1_rfc_rxdc_tune(mut c: *mut fm1_rf_cal) -> ::core::ffi::c_int {
    static mut gs: [[uint8_t; 3]; 4] = [
        [
            0 as ::core::ffi::c_int as uint8_t,
            0 as ::core::ffi::c_int as uint8_t,
            127 as ::core::ffi::c_int as uint8_t,
        ],
        [
            1 as ::core::ffi::c_int as uint8_t,
            0 as ::core::ffi::c_int as uint8_t,
            127 as ::core::ffi::c_int as uint8_t,
        ],
        [
            1 as ::core::ffi::c_int as uint8_t,
            3 as ::core::ffi::c_int as uint8_t,
            69 as ::core::ffi::c_int as uint8_t,
        ],
        [
            1 as ::core::ffi::c_int as uint8_t,
            9 as ::core::ffi::c_int as uint8_t,
            14 as ::core::ffi::c_int as uint8_t,
        ],
    ];
    let mut t0: uint32_t = fm1_ticks();
    let mut g: uint32_t = 0;
    let mut j: uint32_t = 0;
    let mut bi: int32_t = 0;
    let mut bq: int32_t = 0;
    let mut s: int32_t = 0;
    let mut m: int32_t = 0;
    fm1_rfc_phy_rst();
    fm1_bbp_win_wr(0 as uint32_t, 0x15 as uint32_t, 0 as uint32_t);
    fm1_bbp_win_wr(0 as uint32_t, 0x14 as uint32_t, 0 as uint32_t);
    fm1_rfc_cca_for_trim();
    fm1_rfc_loop_test();
    fm1_bbp_win_wr(2 as uint32_t, 0 as uint32_t, 3 as uint32_t);
    fm1_bbp_win_wr(2 as uint32_t, 0x5f as uint32_t, 16 as uint32_t);
    fm1_bbp_win_wr(3 as uint32_t, 0 as uint32_t, 62 as uint32_t);
    fm1_bbp_win_wr(3 as uint32_t, 0x1b as uint32_t, 56 as uint32_t);
    fm1_bbp_win_wr(3 as uint32_t, 0x8 as uint32_t, 0xc0 as uint32_t);
    fm1_bbp_win_wr(3 as uint32_t, 0x13 as uint32_t, 0 as uint32_t);
    fm1_bbp_win_wr(3 as uint32_t, 0x14 as uint32_t, 56 as uint32_t);
    fm1_bbp_win_wr(3 as uint32_t, 0x14 as uint32_t, 52 as uint32_t);
    fm1_rfc_vga_gain(40 as uint32_t);
    (*c).abort = 0 as uint8_t;
    g = 0 as uint32_t;
    while g < 4 as uint32_t && (*c).abort == 0 {
        fm1_rfc_rmw(
            0x1190c as uint32_t,
            (3 as uint32_t) << 6 as ::core::ffi::c_int,
            (gs[g as usize][0 as ::core::ffi::c_int as usize] as uint32_t)
                << 6 as ::core::ffi::c_int,
        );
        fm1_rfc_rmw(
            0x11910 as uint32_t,
            (0xf as uint32_t) << 8 as ::core::ffi::c_int,
            (gs[g as usize][1 as ::core::ffi::c_int as usize] as uint32_t)
                << 8 as ::core::ffi::c_int,
        );
        fm1_rfc_rmw(
            0x11910 as uint32_t,
            0x7f as uint32_t,
            gs[g as usize][2 as ::core::ffi::c_int as usize] as uint32_t,
        );
        fm1_rfc_anl_rxdc(7 as uint32_t, 16 as uint32_t, 0 as int32_t);
        fm1_rfc_anl_rxdc(17 as uint32_t, 26 as uint32_t, 0 as int32_t);
        bq = 0 as ::core::ffi::c_int as int32_t;
        bi = bq;
        s = 256 as ::core::ffi::c_int as int32_t;
        j = 0 as uint32_t;
        while j < 12 as uint32_t && (*c).abort == 0 {
            m = fm1_rfc_dem(c, 1 as uint32_t);
            if (*c).abort != 0 {
                break;
            }
            if m > 0 as int32_t && bi > -(510 as int32_t) {
                bi -= s;
            } else if m < 0 as int32_t && bi < 510 as int32_t {
                bi += s;
            }
            fm1_rfc_anl_rxdc(7 as uint32_t, 16 as uint32_t, bi);
            m = fm1_rfc_dem(c, 2 as uint32_t);
            if m > 0 as int32_t && bq > -(510 as int32_t) {
                bq -= s;
            } else if m < 0 as int32_t && bq < 510 as int32_t {
                bq += s;
            }
            fm1_rfc_anl_rxdc(17 as uint32_t, 26 as uint32_t, bq);
            s = if s > 1 as int32_t {
                s >> 1 as ::core::ffi::c_int
            } else {
                1 as int32_t
            };
            j = j.wrapping_add(1);
        }
        if (*c).abort != 0 {
            break;
        }
        (*c).rx_dc[g as usize][0 as ::core::ffi::c_int as usize] =
            fm1_rfc_anl_rxdc(7 as uint32_t, 16 as uint32_t, bi) as uint16_t;
        (*c).rx_dc[g as usize][1 as ::core::ffi::c_int as usize] =
            fm1_rfc_anl_rxdc(17 as uint32_t, 26 as uint32_t, bq) as uint16_t;
        g = g.wrapping_add(1);
    }
    (*c).us_rxdc = fm1_rfc_us_since(t0);
    if (*c).abort != 0 {
        fm1_rfc_anl_rxdc(7 as uint32_t, 16 as uint32_t, 0 as int32_t);
        fm1_rfc_anl_rxdc(17 as uint32_t, 26 as uint32_t, 0 as int32_t);
        while g < 4 as uint32_t {
            (*c).rx_dc[g as usize][1 as ::core::ffi::c_int as usize] = 0x200 as uint16_t;
            (*c).rx_dc[g as usize][0 as ::core::ffi::c_int as usize] =
                (*c).rx_dc[g as usize][1 as ::core::ffi::c_int as usize];
            g = g.wrapping_add(1);
        }
        return FM1_RF_CAL_E_RXDC as ::core::ffi::c_int;
    }
    return FM1_RF_CAL_OK as ::core::ffi::c_int;
}
unsafe extern "C" fn fm1_rfc_crc16(mut p: *const uint8_t, mut n: uint32_t) -> uint32_t {
    let mut crc: uint32_t = 0 as uint32_t;
    let mut i: uint32_t = 0;
    let mut b: uint32_t = 0;
    i = 0 as uint32_t;
    while i < n {
        crc ^= (*p.offset(i as isize) as uint32_t) << 8 as ::core::ffi::c_int;
        b = 0 as uint32_t;
        while b < 8 as uint32_t {
            crc = if crc & 0x8000 as uint32_t != 0 {
                (crc << 1 as ::core::ffi::c_int ^ 0x1021 as uint32_t) & 0xffff as uint32_t
            } else {
                crc << 1 as ::core::ffi::c_int & 0xffff as uint32_t
            };
            b = b.wrapping_add(1);
        }
        i = i.wrapping_add(1);
    }
    return crc;
}
unsafe extern "C" fn fm1_rfc_record(mut c: *const fm1_rf_cal, mut x187: *mut uint8_t) {
    let mut k: uint32_t = 0;
    let mut r: uint32_t = 0;
    let mut mag: uint32_t = 0;
    k = 0 as uint32_t;
    while k < 68 as uint32_t {
        *x187.offset(k as isize) = 0 as uint8_t;
        k = k.wrapping_add(1);
    }
    k = 0 as uint32_t;
    while k < 6 as uint32_t {
        r = (*c).tx[k as usize] as uint32_t & 0x3ff as uint32_t;
        fm1_rfc_put32(
            x187.offset((4 as uint32_t).wrapping_mul(k) as isize),
            if k == FM1_RFC_TX_IG as ::core::ffi::c_int as uint32_t
                || k == FM1_RFC_TX_QG as ::core::ffi::c_int as uint32_t
            {
                r
            } else {
                fm1_rfc_sext10(r) as uint32_t
            },
        );
        k = k.wrapping_add(1);
    }
    *x187.offset(24 as ::core::ffi::c_int as isize) =
        (::core::ptr::read_volatile(0x1191c as ::core::ffi::c_uint as uintptr_t as *mut uint32_t)
            >> 8 as ::core::ffi::c_int
            & 0x7f as uint32_t) as uint8_t;
    *x187.offset(25 as ::core::ffi::c_int as isize) =
        (::core::ptr::read_volatile(0x11920 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t)
            & 0x7f as uint32_t) as uint8_t;
    *x187.offset(26 as ::core::ffi::c_int as isize) = 255 as uint8_t;
    *x187.offset(27 as ::core::ffi::c_int as isize) = 255 as uint8_t;
    r = ::core::ptr::read_volatile(0x11908 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
    mag = r >> 7 as ::core::ffi::c_int & 0x1ff as uint32_t;
    fm1_rfc_put32(
        x187.offset(32 as ::core::ffi::c_int as isize),
        if r & (1 as uint32_t) << 16 as ::core::ffi::c_int != 0 {
            mag
        } else {
            (0 as uint32_t).wrapping_sub(mag)
        },
    );
    mag = r >> 17 as ::core::ffi::c_int & 0x1ff as uint32_t;
    fm1_rfc_put32(
        x187.offset(36 as ::core::ffi::c_int as isize),
        if r & (1 as uint32_t) << 26 as ::core::ffi::c_int != 0 {
            mag
        } else {
            (0 as uint32_t).wrapping_sub(mag)
        },
    );
    fm1_rfc_put32(
        x187.offset(40 as ::core::ffi::c_int as isize),
        ::core::ptr::read_volatile(0x1195c as ::core::ffi::c_uint as uintptr_t as *mut uint32_t),
    );
    fm1_rfc_put32(
        x187.offset(44 as ::core::ffi::c_int as isize),
        ::core::ptr::read_volatile(0x11960 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t),
    );
    k = 0 as uint32_t;
    while k < 8 as uint32_t {
        *x187.offset((48 as uint32_t).wrapping_add((2 as uint32_t).wrapping_mul(k)) as isize) = (*c)
            .rx_dc[(k >> 1 as ::core::ffi::c_int) as usize][(k & 1 as uint32_t) as usize]
            as uint8_t;
        *x187.offset((49 as uint32_t).wrapping_add((2 as uint32_t).wrapping_mul(k)) as isize) =
            ((*c).rx_dc[(k >> 1 as ::core::ffi::c_int) as usize][(k & 1 as uint32_t) as usize]
                as ::core::ffi::c_int
                >> 8 as ::core::ffi::c_int) as uint8_t;
        k = k.wrapping_add(1);
    }
    r = fm1_rfc_crc16(x187 as *const uint8_t, 64 as uint32_t);
    *x187.offset(64 as ::core::ffi::c_int as isize) = r as uint8_t;
    *x187.offset(65 as ::core::ffi::c_int as isize) = (r >> 8 as ::core::ffi::c_int) as uint8_t;
}
unsafe extern "C" fn fm1_rf_cal_trim(
    mut c: *mut fm1_rf_cal,
    mut x187: *mut uint8_t,
) -> ::core::ffi::c_int {
    let mut t0: uint32_t = fm1_ticks();
    let mut t: uint32_t = 0;
    let mut bbp0: uint32_t = fm1_ble_rf_stat.bbp_timeouts;
    let mut g: uint32_t = 0;
    let mut r: ::core::ffi::c_int = 0;
    (*c).err = FM1_RF_CAL_OK as ::core::ffi::c_int as int32_t;
    (*c).dem_reads = 0 as uint32_t;
    (*c).abort = 0 as uint8_t;
    (*c).txlo_q = 64 as uint8_t;
    (*c).txlo_i = (*c).txlo_q;
    g = 0 as uint32_t;
    while g < 4 as uint32_t {
        (*c).rx_dc[g as usize][1 as ::core::ffi::c_int as usize] = 0x200 as uint16_t;
        (*c).rx_dc[g as usize][0 as ::core::ffi::c_int as usize] =
            (*c).rx_dc[g as usize][1 as ::core::ffi::c_int as usize];
        g = g.wrapping_add(1);
    }
    (*c).tx[FM1_RFC_TX_QG as ::core::ffi::c_int as usize] = 1023 as ::core::ffi::c_int as int32_t;
    (*c).tx[FM1_RFC_TX_IG as ::core::ffi::c_int as usize] =
        (*c).tx[FM1_RFC_TX_QG as ::core::ffi::c_int as usize];
    (*c).tx[FM1_RFC_TX_QDC as ::core::ffi::c_int as usize] = 0 as ::core::ffi::c_int as int32_t;
    (*c).tx[FM1_RFC_TX_IDC as ::core::ffi::c_int as usize] =
        (*c).tx[FM1_RFC_TX_QDC as ::core::ffi::c_int as usize];
    (*c).tx[FM1_RFC_TX_QP as ::core::ffi::c_int as usize] =
        (*c).tx[FM1_RFC_TX_IDC as ::core::ffi::c_int as usize];
    (*c).tx[FM1_RFC_TX_IP as ::core::ffi::c_int as usize] =
        (*c).tx[FM1_RFC_TX_QP as ::core::ffi::c_int as usize];
    (*c).us_txiq = 0 as uint32_t;
    t = fm1_ticks();
    r = fm1_rfc_rx_tune(c);
    (*c).us_filter = fm1_rfc_us_since(t);
    if r != 0 && (*c).err == 0 {
        (*c).err = r as int32_t;
    }
    fm1_rfc_en_set(2 as uint32_t);
    fm1_rfc_cal_att(1 as uint32_t);
    r = fm1_rfc_txiq_tune(c);
    if r != 0 && (*c).err == 0 {
        (*c).err = r as int32_t;
    }
    fm1_rfc_hp_close();
    fm1_rfc_en_set(0 as uint32_t);
    let fresh61 = (0x11904 as ::core::ffi::c_uint as uintptr_t as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh61,
        (::core::ptr::read_volatile::<uint32_t>(fresh61 as *const uint32_t) as ::core::ffi::c_uint
            & !((1 as ::core::ffi::c_uint) << 15 as ::core::ffi::c_int)) as uint32_t
            as uint32_t,
    );
    r = fm1_rfc_rxdc_tune(c);
    if r != 0 && (*c).err == 0 {
        (*c).err = r as int32_t;
    }
    fm1_rfc_hp_open();
    fm1_rfc_en_set(3 as uint32_t);
    fm1_rfc_cal_att(0 as uint32_t);
    fm1_rfc_record(c, x187);
    (*c).bbp_timeouts = fm1_ble_rf_stat.bbp_timeouts.wrapping_sub(bbp0);
    (*c).us_total = fm1_rfc_us_since(t0);
    return (*c).err as ::core::ffi::c_int;
}
unsafe extern "C" fn fm1_rfc_anl_field(
    mut v: uint32_t,
    mut shift: uint32_t,
    mut sbit: uint32_t,
    mut dc: int32_t,
) -> uint32_t {
    let mut d: int16_t = dc as int16_t;
    v = (v as ::core::ffi::c_uint & !((0x1ff as ::core::ffi::c_uint) << shift)) as uint32_t;
    if d as ::core::ffi::c_int >= 0 as ::core::ffi::c_int {
        return v | (d as uint32_t & 0x1ff as uint32_t) << shift | (1 as uint32_t) << sbit;
    }
    return (v | (-(d as ::core::ffi::c_int) as uint32_t & 0x1ff as uint32_t) << shift)
        & !((1 as uint32_t) << sbit);
}
unsafe extern "C" fn fm1_rf_cal_reg(
    mut addr: uint32_t,
    mut v: uint32_t,
    mut x187: *const uint8_t,
) -> uint32_t {
    let mut bw2: uint32_t = *x187.offset(42 as ::core::ffi::c_int as isize) as uint32_t;
    match addr {
        71964 => {
            return v & !((0x7f as uint32_t) << 8 as ::core::ffi::c_int)
                | ((*x187.offset(24 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
                    & 0x7f as ::core::ffi::c_uint) as uint32_t)
                    << 8 as ::core::ffi::c_int;
        }
        71968 => {
            return v & !(0x7f as uint32_t | (0xff as uint32_t) << 10 as ::core::ffi::c_int)
                | *x187.offset(25 as ::core::ffi::c_int as isize) as uint32_t & 0x7f as uint32_t
                | bw2 << 10 as ::core::ffi::c_int;
        }
        71952 => {
            return v & !((0xff as uint32_t) << 14 as ::core::ffi::c_int)
                | bw2 << 14 as ::core::ffi::c_int;
        }
        71944 => {
            v = fm1_rfc_anl_field(
                v,
                7 as uint32_t,
                16 as uint32_t,
                fm1_rfc_u32(x187.offset(32 as ::core::ffi::c_int as isize)) as int32_t,
            );
            return fm1_rfc_anl_field(
                v,
                17 as uint32_t,
                26 as uint32_t,
                fm1_rfc_u32(x187.offset(36 as ::core::ffi::c_int as isize)) as int32_t,
            );
        }
        72028 => return fm1_rfc_u32(x187.offset(40 as ::core::ffi::c_int as isize)),
        72032 => return fm1_rfc_u32(x187.offset(44 as ::core::ffi::c_int as isize)),
        _ => return v,
    };
}
unsafe extern "C" fn fm1_rf_cal_win(
    mut w: uint32_t,
    mut entry: uint32_t,
    mut v: uint32_t,
    mut x187: *const uint8_t,
) -> uint32_t {
    let mut k: uint32_t = 0;
    if w == 2 as uint32_t {
        if entry >= 0x4 as uint32_t && entry <= 0x9 as uint32_t {
            return fm1_rfc_u32(
                x187.offset(
                    (4 as uint32_t).wrapping_mul(entry.wrapping_sub(4 as uint32_t)) as isize,
                ),
            ) >> 2 as ::core::ffi::c_int
                & 0xff as uint32_t;
        }
        if entry == 0x61 as uint32_t {
            v = 0 as uint32_t;
            k = 0 as uint32_t;
            while k < 4 as uint32_t {
                v = (v as ::core::ffi::c_uint
                    | ((fm1_rfc_u32(x187.offset((4 as uint32_t).wrapping_mul(k) as isize))
                        & 3 as uint32_t)
                        << (2 as uint32_t).wrapping_mul(k))
                        as ::core::ffi::c_uint) as uint32_t;
                k = k.wrapping_add(1);
            }
            return v;
        }
        if entry == 0x62 as uint32_t {
            return v & !(0xf as uint32_t)
                | fm1_rfc_u32(x187.offset(16 as ::core::ffi::c_int as isize)) & 3 as uint32_t
                | (fm1_rfc_u32(x187.offset(20 as ::core::ffi::c_int as isize)) & 3 as uint32_t)
                    << 2 as ::core::ffi::c_int;
        }
    } else if w == 3 as uint32_t {
        if entry == 0x9 as uint32_t {
            return *x187.offset(26 as ::core::ffi::c_int as isize) as uint32_t;
        }
        if entry == 0xb as uint32_t {
            return *x187.offset(27 as ::core::ffi::c_int as isize) as uint32_t;
        }
        if entry == 0xa as uint32_t {
            return *x187.offset(28 as ::core::ffi::c_int as isize) as uint32_t;
        }
        if entry == 0xc as uint32_t {
            return *x187.offset(29 as ::core::ffi::c_int as isize) as uint32_t;
        }
    }
    return v;
}
unsafe extern "C" fn fm1_rf_cal_rfd_w0(
    mut entry: uint32_t,
    mut w0: uint32_t,
    mut x187: *const uint8_t,
) -> uint32_t {
    let mut g: uint32_t = 0;
    let mut i: uint32_t = 0;
    let mut q: uint32_t = 0;
    if entry < 128 as uint32_t || entry > 223 as uint32_t {
        return w0;
    }
    g = (if entry < 133 as uint32_t {
        0 as ::core::ffi::c_uint
    } else if entry < 180 as uint32_t {
        1 as ::core::ffi::c_uint
    } else if entry < 186 as uint32_t {
        2 as ::core::ffi::c_uint
    } else {
        3 as ::core::ffi::c_uint
    }) as uint32_t;
    i = *x187.offset((48 as uint32_t).wrapping_add((4 as uint32_t).wrapping_mul(g)) as isize)
        as uint32_t
        | (*x187.offset((49 as uint32_t).wrapping_add((4 as uint32_t).wrapping_mul(g)) as isize)
            as uint32_t)
            << 8 as ::core::ffi::c_int;
    q = *x187.offset((50 as uint32_t).wrapping_add((4 as uint32_t).wrapping_mul(g)) as isize)
        as uint32_t
        | (*x187.offset((51 as uint32_t).wrapping_add((4 as uint32_t).wrapping_mul(g)) as isize)
            as uint32_t)
            << 8 as ::core::ffi::c_int;
    return w0 & 0xfff as uint32_t
        | (i & 0x3ff as uint32_t) << 12 as ::core::ffi::c_int
        | q << 22 as ::core::ffi::c_int;
}
unsafe extern "C" fn fm1_rf_cal_rfd_w1(
    mut c: *const fm1_rf_cal,
    mut entry: uint32_t,
    mut w1: uint32_t,
) -> uint32_t {
    if entry >= 128 as uint32_t {
        return w1;
    }
    return w1 & !((0x7f as uint32_t) << 9 as ::core::ffi::c_int)
        | fm1_rf_cal_bank(c, w1 >> 21 as ::core::ffi::c_int & 0xff as uint32_t)
            << 9 as ::core::ffi::c_int;
}
unsafe extern "C" fn fm1_rf_cal_bt_trims(
    mut x187: *const uint8_t,
    mut w2fc08: *mut uint32_t,
    mut w2fc10: *mut uint32_t,
) {
    let mut k1: uint32_t = fm1_rfc_u32(x187.offset(0 as ::core::ffi::c_int as isize))
        >> 3 as ::core::ffi::c_int
        & 0xff as uint32_t;
    let mut k2: uint32_t = fm1_rfc_u32(x187.offset(8 as ::core::ffi::c_int as isize))
        >> 3 as ::core::ffi::c_int
        & 0xff as uint32_t;
    let mut k3: int32_t = (fm1_rfc_u32(x187.offset(4 as ::core::ffi::c_int as isize)) as int32_t
        + fm1_rfc_u32(x187.offset(12 as ::core::ffi::c_int as isize)) as int32_t)
        / 8 as int32_t;
    let mut ofsi: int32_t =
        fm1_rfc_u32(x187.offset(16 as ::core::ffi::c_int as isize)) as int32_t / 4 as int32_t;
    let mut ofsq: int32_t =
        fm1_rfc_u32(x187.offset(20 as ::core::ffi::c_int as isize)) as int32_t / 4 as int32_t;
    let mut v: uint32_t = *w2fc10;
    v = v & !(0xff as uint32_t) | k1;
    v = v & !(0xff00 as uint32_t) | k2 << 8 as ::core::ffi::c_int;
    v = v & !(0xff0000 as uint32_t)
        | ((0 as uint32_t).wrapping_sub(k3 as uint32_t & 0xff as uint32_t) & 0xff as uint32_t)
            << 16 as ::core::ffi::c_int;
    *w2fc10 = v;
    v = *w2fc08;
    v = v & !(0x3ff as uint32_t) | ofsi as uint32_t & 0x3ff as uint32_t;
    v = v & !((0x3ff as uint32_t) << 10 as ::core::ffi::c_int)
        | (ofsq as uint32_t & 0x3ff as uint32_t) << 10 as ::core::ffi::c_int;
    *w2fc08 = v;
}
static mut fm1_rf_cal_on: uint8_t = 0;
static mut fm1_rfc: fm1_rf_cal = fm1_rf_cal {
    limit: [0; 48],
    top: 0,
    mid: 0,
    mid_found: 0,
    bank121: 0,
    flt: [0; 3],
    txlo_i: 0,
    txlo_q: 0,
    abort: 0,
    rx_dc: [[0; 2]; 4],
    tx: [0; 6],
    us_scan: 0,
    us_filter: 0,
    us_txlo: 0,
    us_txiq: 0,
    us_rxdc: 0,
    us_total: 0,
    to_filter: 0,
    to_dem: 0,
    bbp_timeouts: 0,
    dem_reads: 0,
    err: 0,
};
static mut fm1_rfc_x187: [uint8_t; 68] = [0; 68];
static mut fm1_rfc_trimmed: uint8_t = 0;
static mut fm1_rfc_scanned: uint8_t = 0;
static mut fm1_rfc_scan_rc: ::core::ffi::c_int = 0;
static mut fm1_rfc_trim_rc: ::core::ffi::c_int = 0;
unsafe extern "C" fn fm1_rfc_is187(
    mut trim: *const uint8_t,
    mut nt: uint32_t,
) -> ::core::ffi::c_int {
    let mut i: uint32_t = 0;
    i = 0 as uint32_t;
    while i < nt {
        if ble_rf_fields[(4 as ::core::ffi::c_uint)
            .wrapping_mul(*trim.offset(i as isize) as ::core::ffi::c_uint)
            as usize] as ::core::ffi::c_uint
            & 3 as ::core::ffi::c_uint
            == 3 as ::core::ffi::c_uint
        {
            return 1 as ::core::ffi::c_int;
        }
        i = i.wrapping_add(1);
    }
    return 0 as ::core::ffi::c_int;
}
unsafe extern "C" fn fm1_rfc_before_187() {
    if fm1_rf_cal_on as ::core::ffi::c_int != 0 && fm1_rfc_trimmed == 0 {
        fm1_rfc_trimmed = 1 as uint8_t;
        fm1_rfc_trim_rc = fm1_rf_cal_trim(&raw mut fm1_rfc, &raw mut fm1_rfc_x187 as *mut uint8_t);
    }
}
unsafe extern "C" fn fm1_rfc_lut(
    mut entry: uint32_t,
    mut cmd: uint32_t,
    mut w: uint32_t,
) -> uint32_t {
    if fm1_rf_cal_on == 0 {
        return w;
    }
    if cmd == 0xd as uint32_t
        && entry < 128 as uint32_t
        && fm1_rfc_scanned as ::core::ffi::c_int != 0
    {
        return fm1_rf_cal_rfd_w1(&raw mut fm1_rfc, entry, w);
    }
    if cmd == 0xe as uint32_t
        && entry >= 128 as uint32_t
        && entry < 224 as uint32_t
        && fm1_rfc_trimmed as ::core::ffi::c_int != 0
    {
        return fm1_rf_cal_rfd_w0(
            entry,
            w,
            &raw mut fm1_rfc_x187 as *mut uint8_t as *const uint8_t,
        );
    }
    return w;
}
unsafe extern "C" fn fm1_ble_vco_scan(mut fine0: uint32_t) {
    let mut lo: uint32_t = 0 as uint32_t;
    let mut hi: uint32_t = (64 as uint32_t).wrapping_sub(1 as uint32_t);
    let mut b: uint32_t = 0;
    let mut r: uint32_t = 0;
    let mut i: uint32_t = 0;
    ::core::ptr::write_volatile((0x1193c as ::core::ffi::c_uint as *mut uint32_t), fine0);
    fm1_ble_rf_stat.scan_found = 0 as uint8_t;
    fm1_ble_rf_stat.scan_steps = 0 as uint8_t;
    while lo <= hi {
        b = lo.wrapping_add(hi).wrapping_div(2 as uint32_t);
        ::core::ptr::write_volatile(
            (0x11938 as ::core::ffi::c_uint as *mut uint32_t),
            ::core::ptr::read_volatile(0x11938 as ::core::ffi::c_uint as *mut uint32_t)
                & !((0x7f as uint32_t) << 19 as ::core::ffi::c_int)
                | b << 19 as ::core::ffi::c_int,
        );
        let fresh62 = (0x11938 as ::core::ffi::c_uint as *mut uint32_t);
        ::core::ptr::write_volatile(
            fresh62,
            (::core::ptr::read_volatile::<uint32_t>(fresh62 as *const uint32_t)
                as ::core::ffi::c_uint
                & !((1 as ::core::ffi::c_uint) << 16 as ::core::ffi::c_int)) as uint32_t
                as uint32_t,
        );
        let fresh63 = (0x11938 as ::core::ffi::c_uint as *mut uint32_t);
        ::core::ptr::write_volatile(
            fresh63,
            (::core::ptr::read_volatile::<uint32_t>(fresh63 as *const uint32_t)
                as ::core::ffi::c_uint
                & !((1 as ::core::ffi::c_uint) << 18 as ::core::ffi::c_int)) as uint32_t
                as uint32_t,
        );
        let fresh64 = (0x11934 as ::core::ffi::c_uint as *mut uint32_t);
        ::core::ptr::write_volatile(
            fresh64,
            (::core::ptr::read_volatile::<uint32_t>(fresh64 as *const uint32_t)
                as ::core::ffi::c_uint
                & !((1 as ::core::ffi::c_uint) << 24 as ::core::ffi::c_int)) as uint32_t
                as uint32_t,
        );
        fm1_delay_us(2 as uint32_t);
        let fresh65 = (0x11938 as ::core::ffi::c_uint as *mut uint32_t);
        ::core::ptr::write_volatile(
            fresh65,
            (::core::ptr::read_volatile::<uint32_t>(fresh65 as *const uint32_t)
                as ::core::ffi::c_uint
                | (1 as ::core::ffi::c_uint) << 16 as ::core::ffi::c_int) as uint32_t
                as uint32_t,
        );
        fm1_delay_us(2 as uint32_t);
        let fresh66 = (0x11934 as ::core::ffi::c_uint as *mut uint32_t);
        ::core::ptr::write_volatile(
            fresh66,
            (::core::ptr::read_volatile::<uint32_t>(fresh66 as *const uint32_t)
                as ::core::ffi::c_uint
                | (1 as ::core::ffi::c_uint) << 24 as ::core::ffi::c_int) as uint32_t
                as uint32_t,
        );
        let fresh67 = (0x11938 as ::core::ffi::c_uint as *mut uint32_t);
        ::core::ptr::write_volatile(
            fresh67,
            (::core::ptr::read_volatile::<uint32_t>(fresh67 as *const uint32_t)
                as ::core::ffi::c_uint
                | (1 as ::core::ffi::c_uint) << 18 as ::core::ffi::c_int) as uint32_t
                as uint32_t,
        );
        fm1_delay_us(50 as uint32_t);
        let fresh68 = (0x11968 as ::core::ffi::c_uint as *mut uint32_t);
        ::core::ptr::write_volatile(
            fresh68,
            (::core::ptr::read_volatile::<uint32_t>(fresh68 as *const uint32_t)
                as ::core::ffi::c_uint
                | (1 as ::core::ffi::c_uint) << 28 as ::core::ffi::c_int) as uint32_t
                as uint32_t,
        );
        i = 0 as uint32_t;
        while i < 8 as uint32_t {
            ::core::ptr::write_volatile(
                (0x11978 as ::core::ffi::c_uint as *mut uint32_t),
                1 as uint32_t,
            );
            i = i.wrapping_add(1);
        }
        ::core::ptr::write_volatile(
            (0x11978 as ::core::ffi::c_uint as *mut uint32_t),
            0 as uint32_t,
        );
        r = ::core::ptr::read_volatile(0x11978 as ::core::ffi::c_uint as *mut uint32_t);
        fm1_ble_rf_stat.scan_steps = fm1_ble_rf_stat.scan_steps.wrapping_add(1);
        fm1_ble_rf_stat.scan_result = r;
        fm1_ble_rf_stat.scan_band = b as uint8_t;
        if r & (1 as uint32_t) << 17 as ::core::ffi::c_int != 0 {
            lo = b.wrapping_add(1 as uint32_t);
        } else if r & (1 as uint32_t) << 18 as ::core::ffi::c_int != 0 {
            if b == 0 {
                break;
            }
            hi = b.wrapping_sub(1 as uint32_t);
        } else {
            fm1_ble_rf_stat.scan_found = 1 as uint8_t;
            break;
        }
    }
}
unsafe extern "C" fn fm1_rf_field(
    mut v: uint32_t,
    mut f: uint32_t,
    mut rec: *const *const uint8_t,
) -> uint32_t {
    let mut d: *const uint8_t = (&raw const ble_rf_fields as *const uint8_t)
        .offset((4 as uint32_t).wrapping_mul(f) as isize)
        as *const uint8_t;
    let mut x: uint32_t = *(*rec.offset(
        (*d.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
            & 3 as ::core::ffi::c_uint) as isize,
    ))
    .offset(*d.offset(1 as ::core::ffi::c_int as isize) as isize)
        as uint32_t;
    let mut s: uint32_t = *d.offset(2 as ::core::ffi::c_int as isize) as uint32_t;
    let mut w: uint32_t =
        *d.offset(3 as ::core::ffi::c_int as isize) as uint32_t & 0x7f as uint32_t;
    let mut m: uint32_t = 0;
    if *d.offset(3 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
        & 0x80 as ::core::ffi::c_uint
        != 0
    {
        return if x != 0 { x } else { v };
    }
    m = (((1 as ::core::ffi::c_uint) << w).wrapping_sub(1 as ::core::ffi::c_uint) << s) as uint32_t;
    return v & !m | x << s & m;
}
unsafe extern "C" fn fm1_rf_u32(mut p: *const uint8_t) -> uint32_t {
    return (*p.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
        | (*p.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_int)
            << 8 as ::core::ffi::c_int) as uint32_t
        | (*p.offset(2 as ::core::ffi::c_int as isize) as uint32_t) << 16 as ::core::ffi::c_int
        | (*p.offset(3 as ::core::ffi::c_int as isize) as uint32_t) << 24 as ::core::ffi::c_int;
}
#[cfg_attr(fm1, unsafe(link_section = ".data.fm1_rf_burst"))]
#[inline(never)]
unsafe extern "C" fn fm1_rf_burst_run(
    mut a: *const uint32_t,
    mut v: *const uint32_t,
    mut n: uint32_t,
) {
    let mut i: uint32_t = 0;
    i = 0 as uint32_t;
    while i < n {
        ::core::ptr::write_volatile(
            &raw mut fm1_ble_bc.gop as *mut uint32_t,
            i.wrapping_add(1 as uint32_t),
        );
        ::core::ptr::write_volatile(
            &raw mut fm1_ble_bc.addr as *mut uint32_t,
            *a.offset(i as isize),
        );
        ::core::ptr::write_volatile(
            (*a.offset(i as isize) as uintptr_t as *mut uint32_t),
            *v.offset(i as isize),
        );
        i = i.wrapping_add(1);
    }
}
unsafe extern "C" fn fm1_ble_rf_burst(
    mut pc: uint32_t,
    mut end: uint32_t,
    mut rec: *const *const uint8_t,
) -> uint32_t {
    let mut p: *const uint8_t = &raw const ble_rf_prog as *const uint8_t;
    let mut a: [uint32_t; 32] = [0; 32];
    let mut v: [uint32_t; 32] = [0; 32];
    let mut n: uint32_t = 0 as uint32_t;
    let mut ops: uint32_t = 0 as uint32_t;
    let mut trims: uint32_t = 0 as uint32_t;
    let mut q: uint32_t = pc;
    let mut i: uint32_t = 0;
    let mut ie: uint32_t = 0;
    let mut run: Option<unsafe extern "C" fn(*const uint32_t, *const uint32_t, uint32_t) -> ()> =
        Some(
            fm1_rf_burst_run
                as unsafe extern "C" fn(*const uint32_t, *const uint32_t, uint32_t) -> (),
        );
    let mut trim: [uint8_t; 8] = [0; 8];
    let mut nt: uint8_t = 0 as uint8_t;
    while q < end && *p.offset(q as isize) as ::core::ffi::c_uint != 0x90 as ::core::ffi::c_uint {
        if (*p.offset(q as isize) as ::core::ffi::c_uint) < 0x80 as ::core::ffi::c_uint {
            if n == 32 as uint32_t
                || q.wrapping_add(5 as uint32_t) > end
                || ble_rf_addr[*p.offset(q as isize) as usize] == 0x11900 as uint32_t
            {
                return pc;
            }
            a[n as usize] = ble_rf_addr[*p.offset(q as isize) as usize];
            v[n as usize] = fm1_rf_u32(
                p.offset(q as isize)
                    .offset(1 as ::core::ffi::c_int as isize),
            );
            i = 0 as uint32_t;
            while i < nt as uint32_t {
                v[n as usize] = fm1_rf_field(v[n as usize], trim[i as usize] as uint32_t, rec);
                i = i.wrapping_add(1);
            }
            n = n.wrapping_add(1);
            nt = 0 as uint8_t;
            q = q.wrapping_add(5 as uint32_t);
        } else if *p.offset(q as isize) as ::core::ffi::c_uint == 0x8b as ::core::ffi::c_uint
            && q.wrapping_add(3 as uint32_t) <= end
            && (nt as usize) < ::core::mem::size_of::<[uint8_t; 8]>() as usize
            && (*p.offset(q.wrapping_add(1 as uint32_t) as isize) as ::core::ffi::c_uint)
                < 52 as ::core::ffi::c_uint
        {
            let fresh69 = nt;
            nt = nt.wrapping_add(1);
            trim[fresh69 as usize] = *p.offset(q.wrapping_add(1 as uint32_t) as isize);
            trims = trims.wrapping_add(1);
            q = q.wrapping_add(3 as uint32_t);
        } else {
            return pc;
        }
        ops = ops.wrapping_add(1);
    }
    if nt != 0 {
        return pc;
    }
    ::core::ptr::write_volatile(
        &raw mut fm1_ble_bc.op as *mut uint32_t,
        fm1_ble_rf_stat.ops.wrapping_add(1 as uint32_t),
    );
    ie = fm1_ble_irq_save();
    ::core::ptr::read_volatile(&raw const run).expect("non-null function pointer")(
        &raw mut a as *mut uint32_t,
        &raw mut v as *mut uint32_t,
        n,
    );
    fm1_set_icfg(ie);
    fm1_ble_rf_stat.ops = fm1_ble_rf_stat.ops.wrapping_add(ops);
    fm1_ble_rf_stat.trims = fm1_ble_rf_stat.trims.wrapping_add(trims);
    fm1_ble_rf_stat.burst = n as uint8_t;
    return q;
}
unsafe extern "C" fn fm1_ble_rf_tick() {
    fm1_ble_rf_stat.ops = fm1_ble_rf_stat.ops.wrapping_add(1);
    ::core::ptr::write_volatile(&raw mut fm1_ble_bc.op as *mut uint32_t, fm1_ble_rf_stat.ops);
    ::core::ptr::write_volatile(
        &raw mut fm1_ble_bc.gop as *mut uint32_t,
        fm1_ble_rf_stat.ops.wrapping_sub(fm1_ble_rf_stat.group_op),
    );
}
unsafe extern "C" fn fm1_ble_rf_lut2(mut p: *const uint8_t) -> uint32_t {
    let mut n: uint32_t =
        (*p.offset(4 as ::core::ffi::c_int as isize) as uint32_t).wrapping_add(1 as uint32_t);
    let mut na: uint32_t = *p.offset(5 as ::core::ffi::c_int as isize) as uint32_t;
    let mut wa: uint32_t = 0 as uint32_t;
    let mut wb: uint32_t = 0 as uint32_t;
    let mut i: uint32_t = 0;
    let mut da: *const uint8_t = p.offset(7 as ::core::ffi::c_int as isize);
    let mut db: *const uint8_t = da.offset((4 as uint32_t).wrapping_mul(na) as isize);
    let mut ix: *const uint8_t = db.offset(
        (4 as ::core::ffi::c_uint)
            .wrapping_mul(*p.offset(6 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint)
            as isize,
    );
    i = 0 as uint32_t;
    while i < n {
        if i != 0 {
            fm1_ble_rf_tick();
        }
        wa = wa.wrapping_add(fm1_rf_u32(da.offset(
            (4 as ::core::ffi::c_uint).wrapping_mul(
                *ix.offset((2 as uint32_t).wrapping_mul(i) as isize) as ::core::ffi::c_uint,
            ) as isize,
        )));
        fm1_rfspi(
            (*p.offset(3 as ::core::ffi::c_int as isize) as uint32_t).wrapping_add(i),
            *p.offset(1 as ::core::ffi::c_int as isize) as uint32_t,
            fm1_rfc_lut(
                (*p.offset(3 as ::core::ffi::c_int as isize) as uint32_t).wrapping_add(i),
                *p.offset(1 as ::core::ffi::c_int as isize) as uint32_t,
                wa,
            ),
        );
        fm1_ble_rf_tick();
        wb = wb.wrapping_add(fm1_rf_u32(db.offset(
            (4 as ::core::ffi::c_uint).wrapping_mul(
                *ix.offset((2 as uint32_t).wrapping_mul(i).wrapping_add(1 as uint32_t) as isize)
                    as ::core::ffi::c_uint,
            ) as isize,
        )));
        fm1_rfspi(
            (*p.offset(3 as ::core::ffi::c_int as isize) as uint32_t).wrapping_add(i),
            *p.offset(2 as ::core::ffi::c_int as isize) as uint32_t,
            fm1_rfc_lut(
                (*p.offset(3 as ::core::ffi::c_int as isize) as uint32_t).wrapping_add(i),
                *p.offset(2 as ::core::ffi::c_int as isize) as uint32_t,
                wb,
            ),
        );
        i = i.wrapping_add(1);
    }
    fm1_ble_rf_stat.lut_words = (fm1_ble_rf_stat.lut_words as ::core::ffi::c_uint)
        .wrapping_add((2 as uint32_t).wrapping_mul(n) as ::core::ffi::c_uint)
        as uint32_t as uint32_t;
    return ix
        .offset((2 as uint32_t).wrapping_mul(n) as isize)
        .offset_from(p) as isize as uint32_t;
}
unsafe extern "C" fn fm1_ble_rf_wwg(mut p: *const uint8_t) -> uint32_t {
    let mut n: uint32_t = *p.offset(2 as ::core::ffi::c_int as isize) as uint32_t;
    let mut r: uint32_t = *p.offset((3 as uint32_t).wrapping_add(n) as isize) as uint32_t;
    let mut k: uint32_t = 0;
    let mut j: uint32_t = 0;
    let mut v: *const uint8_t = p
        .offset(4 as ::core::ffi::c_uint as isize)
        .offset(n as isize);
    k = 0 as uint32_t;
    while k < r {
        j = 0 as uint32_t;
        while j < n {
            if k | j != 0 {
                fm1_ble_rf_tick();
            }
            let fresh70 = v;
            v = v.offset(1);
            fm1_bbp_win_wr(
                *p.offset(1 as ::core::ffi::c_int as isize) as uint32_t & 3 as uint32_t,
                *p.offset((3 as uint32_t).wrapping_add(j) as isize) as uint32_t,
                *fresh70 as uint32_t,
            );
            j = j.wrapping_add(1);
        }
        k = k.wrapping_add(1);
    }
    return v.offset_from(p) as isize as uint32_t;
}
unsafe extern "C" fn fm1_ble_rf_exec(
    mut pc: uint32_t,
    mut end: uint32_t,
    mut rec: *const *const uint8_t,
    mut depth: ::core::ffi::c_int,
) {
    let mut p: *const uint8_t = &raw const ble_rf_prog as *const uint8_t;
    let mut trim: [uint8_t; 8] = [0; 8];
    let mut rmw: uint8_t = 0 as uint8_t;
    let mut nt: uint8_t = 0 as uint8_t;
    let mut last: uint32_t = 0 as uint32_t;
    let mut v: uint32_t = 0;
    let mut a: uint32_t = 0;
    let mut i: uint32_t = 0;
    let mut n: uint32_t = 0;
    while pc < end {
        let mut op: uint32_t = *p.offset(pc as isize) as uint32_t;
        fm1_ble_rf_tick();
        if op < 0x80 as uint32_t {
            a = ble_rf_addr[op as usize];
            v = fm1_rf_u32(
                p.offset(pc as isize)
                    .offset(1 as ::core::ffi::c_int as isize),
            );
            ::core::ptr::write_volatile(&raw mut fm1_ble_bc.addr as *mut uint32_t, a);
            if a == 0x11900 as uint32_t {
                v = v & !((1 as uint32_t) << 14 as ::core::ffi::c_int)
                    | ::core::ptr::read_volatile(a as uintptr_t as *mut uint32_t)
                        & (1 as uint32_t) << 14 as ::core::ffi::c_int;
            }
            if fm1_rf_cal_on as ::core::ffi::c_int != 0
                && fm1_rfc_is187(&raw mut trim as *mut uint8_t, nt as uint32_t) != 0
            {
                fm1_rfc_before_187();
                i = 0 as uint32_t;
                while i < nt as uint32_t {
                    if ble_rf_fields[(4 as ::core::ffi::c_uint)
                        .wrapping_mul(trim[i as usize] as ::core::ffi::c_uint)
                        as usize] as ::core::ffi::c_uint
                        & 3 as ::core::ffi::c_uint
                        != 3 as ::core::ffi::c_uint
                    {
                        v = fm1_rf_field(v, trim[i as usize] as uint32_t, rec);
                    }
                    i = i.wrapping_add(1);
                }
                v = fm1_rf_cal_reg(
                    a,
                    v,
                    &raw mut fm1_rfc_x187 as *mut uint8_t as *const uint8_t,
                );
            } else {
                i = 0 as uint32_t;
                while i < nt as uint32_t {
                    v = fm1_rf_field(v, trim[i as usize] as uint32_t, rec);
                    i = i.wrapping_add(1);
                }
            }
            if fm1_rf_cal_on as ::core::ffi::c_int != 0
                && fm1_rfc_scanned as ::core::ffi::c_int != 0
                && a == 0x11938 as ::core::ffi::c_uint as *mut uint32_t as uintptr_t as uint32_t
            {
                v = v & !((0x7f as uint32_t) << 19 as ::core::ffi::c_int)
                    | (fm1_rfc.bank121 as uint32_t) << 19 as ::core::ffi::c_int;
            }
            ::core::ptr::write_volatile((a as uintptr_t as *mut uint32_t), v);
            rmw = 0 as uint8_t;
            nt = rmw;
            pc = pc.wrapping_add(5 as uint32_t);
        } else if op & 0xfc as uint32_t == 0x80 as uint32_t {
            v = if rmw as ::core::ffi::c_int != 0 {
                last
            } else {
                *p.offset(pc.wrapping_add(2 as uint32_t) as isize) as uint32_t
            };
            if fm1_rf_cal_on as ::core::ffi::c_int != 0
                && fm1_rfc_is187(&raw mut trim as *mut uint8_t, nt as uint32_t) != 0
            {
                fm1_rfc_before_187();
                i = 0 as uint32_t;
                while i < nt as uint32_t {
                    if ble_rf_fields[(4 as ::core::ffi::c_uint)
                        .wrapping_mul(trim[i as usize] as ::core::ffi::c_uint)
                        as usize] as ::core::ffi::c_uint
                        & 3 as ::core::ffi::c_uint
                        != 3 as ::core::ffi::c_uint
                    {
                        v = fm1_rf_field(v, trim[i as usize] as uint32_t, rec);
                    }
                    i = i.wrapping_add(1);
                }
                v = fm1_rf_cal_win(
                    op & 3 as uint32_t,
                    *p.offset(pc.wrapping_add(1 as uint32_t) as isize) as uint32_t,
                    v,
                    &raw mut fm1_rfc_x187 as *mut uint8_t as *const uint8_t,
                );
            } else {
                i = 0 as uint32_t;
                while i < nt as uint32_t {
                    v = fm1_rf_field(v, trim[i as usize] as uint32_t, rec);
                    i = i.wrapping_add(1);
                }
            }
            fm1_bbp_win_wr(
                op & 3 as uint32_t,
                *p.offset(pc.wrapping_add(1 as uint32_t) as isize) as uint32_t,
                v,
            );
            rmw = 0 as uint8_t;
            nt = rmw;
            pc = pc.wrapping_add(3 as uint32_t);
        } else if op & 0xfc as uint32_t == 0x84 as uint32_t {
            last = fm1_bbp_win_rd(
                op & 3 as uint32_t,
                *p.offset(pc.wrapping_add(1 as uint32_t) as isize) as uint32_t,
            );
            pc = pc.wrapping_add(2 as uint32_t);
        } else if op == 0x88 as uint32_t {
            fm1_bbp(
                *p.offset(pc.wrapping_add(1 as uint32_t) as isize) as uint32_t,
                *p.offset(pc.wrapping_add(2 as uint32_t) as isize) as uint32_t,
                0 as uint32_t,
            );
            pc = pc.wrapping_add(3 as uint32_t);
        } else if op == 0x89 as uint32_t {
            last = fm1_bbp(
                *p.offset(pc.wrapping_add(1 as uint32_t) as isize) as uint32_t,
                0 as uint32_t,
                1 as uint32_t,
            );
            pc = pc.wrapping_add(2 as uint32_t);
        } else if op == 0x8a as uint32_t {
            n = *p.offset(pc.wrapping_add(3 as uint32_t) as isize) as uint32_t;
            i = 0 as uint32_t;
            while i < n {
                fm1_rfspi(
                    (*p.offset(pc.wrapping_add(2 as uint32_t) as isize) as uint32_t)
                        .wrapping_add(i),
                    *p.offset(pc.wrapping_add(1 as uint32_t) as isize) as uint32_t,
                    fm1_rfc_lut(
                        (*p.offset(pc.wrapping_add(2 as uint32_t) as isize) as uint32_t)
                            .wrapping_add(i),
                        *p.offset(pc.wrapping_add(1 as uint32_t) as isize) as uint32_t,
                        fm1_rf_u32(
                            p.offset(pc as isize)
                                .offset(4 as ::core::ffi::c_int as isize)
                                .offset((4 as uint32_t).wrapping_mul(i) as isize),
                        ),
                    ),
                );
                i = i.wrapping_add(1);
            }
            fm1_ble_rf_stat.lut_words = fm1_ble_rf_stat.lut_words.wrapping_add(n);
            pc = (pc as ::core::ffi::c_uint).wrapping_add(
                (4 as uint32_t).wrapping_add((4 as uint32_t).wrapping_mul(n))
                    as ::core::ffi::c_uint,
            ) as uint32_t as uint32_t;
        } else if op == 0x8b as uint32_t {
            if (nt as usize) < ::core::mem::size_of::<[uint8_t; 8]>() as usize
                && (*p.offset(pc.wrapping_add(1 as uint32_t) as isize) as ::core::ffi::c_uint)
                    < 52 as ::core::ffi::c_uint
            {
                let fresh71 = nt;
                nt = nt.wrapping_add(1);
                trim[fresh71 as usize] = *p.offset(pc.wrapping_add(1 as uint32_t) as isize);
            } else {
                fm1_ble_rf_stat.bad_op = op as uint8_t;
            }
            rmw = (rmw as ::core::ffi::c_uint
                | *p.offset(pc.wrapping_add(2 as uint32_t) as isize) as ::core::ffi::c_uint
                    & 1 as ::core::ffi::c_uint) as uint8_t;
            fm1_ble_rf_stat.trims = fm1_ble_rf_stat.trims.wrapping_add(1);
            pc = pc.wrapping_add(3 as uint32_t);
        } else if op == 0x8c as uint32_t {
            n = (*p.offset(pc.wrapping_add(1 as uint32_t) as isize) as ::core::ffi::c_int
                | (*p.offset(pc.wrapping_add(2 as uint32_t) as isize) as ::core::ffi::c_int)
                    << 8 as ::core::ffi::c_int) as uint32_t;
            fm1_delay_us(n);
            fm1_ble_rf_stat.delay_us = fm1_ble_rf_stat.delay_us.wrapping_add(n);
            pc = pc.wrapping_add(3 as uint32_t);
        } else if op == 0x8d as uint32_t {
            if fm1_rf_cal_on != 0 {
                fm1_rfc_scan_rc = fm1_rf_cal_scan(&raw mut fm1_rfc);
                fm1_rfc_scanned = 1 as uint8_t;
            } else {
                fm1_ble_vco_scan(fm1_rf_u32(
                    p.offset(pc as isize)
                        .offset(1 as ::core::ffi::c_int as isize),
                ));
            }
            pc = pc.wrapping_add(5 as uint32_t);
        } else if op == 0x8e as uint32_t {
            a = (*p.offset(pc.wrapping_add(1 as uint32_t) as isize) as ::core::ffi::c_int
                | (*p.offset(pc.wrapping_add(2 as uint32_t) as isize) as ::core::ffi::c_int)
                    << 8 as ::core::ffi::c_int) as uint32_t;
            n = (*p.offset(pc.wrapping_add(3 as uint32_t) as isize) as ::core::ffi::c_int
                | (*p.offset(pc.wrapping_add(4 as uint32_t) as isize) as ::core::ffi::c_int)
                    << 8 as ::core::ffi::c_int) as uint32_t;
            if depth == 0
                && a.wrapping_add(n) <= ::core::mem::size_of::<[uint8_t; 5795]>() as uint32_t
            {
                fm1_ble_rf_exec(a, a.wrapping_add(n), rec, 1 as ::core::ffi::c_int);
            } else {
                fm1_ble_rf_stat.bad_op = op as uint8_t;
            }
            pc = pc.wrapping_add(5 as uint32_t);
        } else if op == 0x8f as uint32_t {
            fm1_ble_rf_stat.skipped = fm1_ble_rf_stat.skipped.wrapping_add(
                (*p.offset(pc.wrapping_add(1 as uint32_t) as isize) as ::core::ffi::c_int
                    | (*p.offset(pc.wrapping_add(2 as uint32_t) as isize) as ::core::ffi::c_int)
                        << 8 as ::core::ffi::c_int) as uint32_t,
            );
            pc = pc.wrapping_add(3 as uint32_t);
        } else if op == 0x91 as uint32_t {
            pc = pc.wrapping_add(fm1_ble_rf_lut2(p.offset(pc as isize)));
        } else if op == 0x92 as uint32_t {
            pc = pc.wrapping_add(fm1_ble_rf_wwg(p.offset(pc as isize)));
            rmw = 0 as uint8_t;
            nt = rmw;
        } else if op == 0x90 as uint32_t {
            fm1_ble_rf_section(*p.offset(pc.wrapping_add(1 as uint32_t) as isize) as uint32_t);
            pc = pc.wrapping_add(2 as uint32_t);
            if (*p.offset(pc.wrapping_sub(1 as uint32_t) as isize) as ::core::ffi::c_uint)
                < 32 as ::core::ffi::c_uint
                && (1 as ::core::ffi::c_uint) << 5 as ::core::ffi::c_int
                    >> *p.offset(pc.wrapping_sub(1 as uint32_t) as isize) as ::core::ffi::c_int
                    & 1 as ::core::ffi::c_uint
                    != 0
            {
                pc = fm1_ble_rf_burst(pc, end, rec);
            }
        } else {
            if op != 0xff as uint32_t {
                fm1_ble_rf_stat.bad_op = op as uint8_t;
            }
            return;
        }
    }
}
unsafe extern "C" fn fm1_ble_rf_run(
    mut x106: *const uint8_t,
    mut x107: *const uint8_t,
    mut x108: *const uint8_t,
    mut x187: *const uint8_t,
) {
    let rec: [*const uint8_t; 4] = [x106, x107, x108, x187];
    fm1_ble_rf_exec(
        0 as uint32_t,
        ::core::mem::size_of::<[uint8_t; 5795]>() as uint32_t,
        &raw const rec as *const *const uint8_t,
        0 as ::core::ffi::c_int,
    );
    if fm1_rf_cal_on as ::core::ffi::c_int != 0 && fm1_rfc_trimmed as ::core::ffi::c_int != 0 {
        fm1_rfc_cal_att(0 as uint32_t);
    }
    fm1_ble_rf_stat.ran = 1 as uint8_t;
}
#[inline(always)]
unsafe extern "C" fn fm1_ble_col_wr(mut link: uint32_t, mut col: uint32_t, mut data: uint32_t) {
    ::core::ptr::write_volatile(
        (0x28020 as ::core::ffi::c_uint as *mut uint32_t),
        data & 0xffff as uint32_t,
    );
    fm1_csync();
    ::core::ptr::write_volatile(
        (0x2801c as ::core::ffi::c_uint as *mut uint32_t),
        col << 10 as ::core::ffi::c_int | link << 4 as ::core::ffi::c_int | 5 as uint32_t,
    );
}
#[inline(always)]
unsafe extern "C" fn fm1_ble_col_rd(mut link: uint32_t, mut col: uint32_t) -> uint32_t {
    ::core::ptr::write_volatile(
        (0x2801c as ::core::ffi::c_uint as *mut uint32_t),
        col << 10 as ::core::ffi::c_int | link << 4 as ::core::ffi::c_int | 2 as uint32_t,
    );
    fm1_csync();
    return ::core::ptr::read_volatile(0x28024 as ::core::ffi::c_uint as *mut uint32_t)
        & 0xffff as uint32_t;
}
unsafe extern "C" fn fm1_ble_link_stop(mut link: uint32_t, mut max_us: uint32_t) -> uint32_t {
    let mut t0: uint32_t = 0;
    let mut d: uint32_t = 0 as uint32_t;
    let mut span: uint32_t = max_us.wrapping_mul(24 as uint32_t);
    let mut polls: uint32_t = max_us
        .wrapping_mul(64 as uint32_t)
        .wrapping_add(1 as uint32_t);
    fm1_ble_col_wr(link, 14 as uint32_t, 0 as uint32_t);
    let fresh21 = (0x28028 as ::core::ffi::c_uint as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh21,
        (::core::ptr::read_volatile::<uint32_t>(fresh21 as *const uint32_t) as ::core::ffi::c_uint
            & !((0x101 as ::core::ffi::c_uint) << link)) as uint32_t as uint32_t,
    );
    let fresh22 = (0x2804c as ::core::ffi::c_uint as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh22,
        (::core::ptr::read_volatile::<uint32_t>(fresh22 as *const uint32_t) as ::core::ffi::c_uint
            & !((0x101 as ::core::ffi::c_uint) << link)) as uint32_t as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2802c as ::core::ffi::c_uint as *mut uint32_t),
        ((0x101 as ::core::ffi::c_uint) << link) as uint32_t,
    );
    t0 = fm1_ticks();
    while ::core::ptr::read_volatile(0x28038 as ::core::ffi::c_uint as *mut uint32_t)
        & 2 as uint32_t
        != 0
        && {
            d = fm1_ticks().wrapping_sub(t0);
            d < span
        }
        && {
            polls = polls.wrapping_sub(1);
            polls != 0
        }
    {}
    if polls == 0 {
        d = span;
    }
    ::core::ptr::write_volatile(
        (0x2802c as ::core::ffi::c_uint as *mut uint32_t),
        ((0x101 as ::core::ffi::c_uint) << link) as uint32_t,
    );
    return d.wrapping_div(24 as uint32_t);
}
unsafe extern "C" fn fm1_ble_link_irqs_on(mut link: uint32_t) {
    ::core::ptr::write_volatile(
        (0x2802c as ::core::ffi::c_uint as *mut uint32_t),
        ((0x1 as ::core::ffi::c_uint) << link) as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2802c as ::core::ffi::c_uint as *mut uint32_t),
        ((0x101 as ::core::ffi::c_uint) << link) as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2804c as ::core::ffi::c_uint as *mut uint32_t),
        ((0x100 as ::core::ffi::c_uint) << link) as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x28028 as ::core::ffi::c_uint as *mut uint32_t),
        ::core::ptr::read_volatile(0x28028 as ::core::ffi::c_uint as *mut uint32_t)
            | (0x1 as uint32_t) << link,
    );
    ::core::ptr::write_volatile(
        (0x28028 as ::core::ffi::c_uint as *mut uint32_t),
        ::core::ptr::read_volatile(0x28028 as ::core::ffi::c_uint as *mut uint32_t)
            | (0x101 as uint32_t) << link,
    );
    ::core::ptr::write_volatile(
        (0x2804c as ::core::ffi::c_uint as *mut uint32_t),
        ((0x101 as ::core::ffi::c_uint) << link) as uint32_t,
    );
}
#[inline(always)]
unsafe extern "C" fn fm1_ble_rx_pending(mut link: uint32_t) -> ::core::ffi::c_int {
    return (::core::ptr::read_volatile(0x28028 as ::core::ffi::c_uint as *mut uint32_t)
        & ::core::ptr::read_volatile(0x28030 as ::core::ffi::c_uint as *mut uint32_t)
        & (0x100 as uint32_t) << link
        != 0 as uint32_t) as ::core::ffi::c_int;
}
#[inline(always)]
unsafe extern "C" fn fm1_ble_rx_ack(mut link: uint32_t) {
    ::core::ptr::write_volatile(
        (0x2802c as ::core::ffi::c_uint as *mut uint32_t),
        ((0x100 as ::core::ffi::c_uint) << link) as uint32_t,
    );
}
#[inline(always)]
unsafe extern "C" fn fm1_ble_event_ack(mut link: uint32_t) {
    ::core::ptr::write_volatile(
        (0x2802c as ::core::ffi::c_uint as *mut uint32_t),
        ((1 as ::core::ffi::c_uint) << link) as uint32_t,
    );
}
unsafe extern "C" fn fm1_ble_event_tail(mut link: uint32_t) {
    if ::core::ptr::read_volatile(0x2804c as ::core::ffi::c_uint as *mut uint32_t)
        & ::core::ptr::read_volatile(0x28050 as ::core::ffi::c_uint as *mut uint32_t)
        & (1 as uint32_t) << link
        != 0
    {
        let fresh72 = (0x2804c as ::core::ffi::c_uint as *mut uint32_t);
        ::core::ptr::write_volatile(
            fresh72,
            (::core::ptr::read_volatile::<uint32_t>(fresh72 as *const uint32_t)
                as ::core::ffi::c_uint
                | (0x100 as ::core::ffi::c_uint) << link) as uint32_t as uint32_t,
        );
    }
    if ::core::ptr::read_volatile(0x28038 as ::core::ffi::c_uint as *mut uint32_t)
        & 0x80 as uint32_t
        != 0
    {
        ::core::ptr::write_volatile(
            (0x28038 as ::core::ffi::c_uint as *mut uint32_t),
            0x40 as ::core::ffi::c_uint as uint32_t,
        );
    }
}
#[inline(always)]
unsafe extern "C" fn fm1_ble_rng32() -> uint32_t {
    return ::core::ptr::read_volatile(0x13b00 as ::core::ffi::c_uint as *mut uint32_t)
        ^ (::core::ptr::read_volatile(0x13b04 as ::core::ffi::c_uint as *mut uint32_t))
            .wrapping_mul(0x9e3779b9 as uint32_t);
}
#[cfg_attr(fm1, unsafe(link_section = ".fm1_stage"))]
static mut pll_storage: ble_pll_storage =
    ble_pll_storage(ble_pll_storage_Inner { words: [0; 243] });
unsafe extern "C" fn fm1_ble_rf_init(
    mut x106: *const uint8_t,
    mut x107: *const uint8_t,
    mut x108: *const uint8_t,
    mut x187: *const uint8_t,
) {
    let mut i: uint32_t = 0;
    fm1_ble_rf_run(x106, x107, x108, x187);
    fm1_ble_rf_section(14 as uint32_t);
    let fresh73 = (0x10010 as ::core::ffi::c_uint as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh73,
        (::core::ptr::read_volatile::<uint32_t>(fresh73 as *const uint32_t) as ::core::ffi::c_uint
            & !((3 as ::core::ffi::c_uint) << 14 as ::core::ffi::c_int)) as uint32_t
            as uint32_t,
    );
    fm1_delay_us(100 as uint32_t);
    let fresh74 = (0x14000 as ::core::ffi::c_uint as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh74,
        (::core::ptr::read_volatile::<uint32_t>(fresh74 as *const uint32_t) as ::core::ffi::c_uint
            | (1 as ::core::ffi::c_uint) << 7 as ::core::ffi::c_int) as uint32_t
            as uint32_t,
    );
    fm1_delay_us(100 as uint32_t);
    ::core::ptr::write_volatile(
        (0x14000 as ::core::ffi::c_uint as *mut uint32_t),
        ::core::ptr::read_volatile(0x14000 as ::core::ffi::c_uint as *mut uint32_t)
            & !((0x1f as uint32_t) << 16 as ::core::ffi::c_int)
            | (0xc as uint32_t) << 16 as ::core::ffi::c_int,
    );
    fm1_delay_us(100 as uint32_t);
    let fresh75 = (0x14000 as ::core::ffi::c_uint as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh75,
        (::core::ptr::read_volatile::<uint32_t>(fresh75 as *const uint32_t) as ::core::ffi::c_uint
            | 1 as ::core::ffi::c_uint) as uint32_t as uint32_t,
    );
    fm1_delay_us(100 as uint32_t);
    let fresh76 = (0x2fc40 as ::core::ffi::c_uint as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh76,
        (::core::ptr::read_volatile::<uint32_t>(fresh76 as *const uint32_t) as ::core::ffi::c_uint
            | (1 as ::core::ffi::c_uint) << 10 as ::core::ffi::c_int) as uint32_t
            as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x20000 as ::core::ffi::c_uint as *mut uint32_t),
        0xc0000000 as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2fc40 as ::core::ffi::c_uint as *mut uint32_t),
        0xffff as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2fc40 as ::core::ffi::c_uint as *mut uint32_t),
        0xfcfd as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2fc78 as ::core::ffi::c_uint as *mut uint32_t),
        0xf as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2fc78 as ::core::ffi::c_uint as *mut uint32_t),
        0x3ff as ::core::ffi::c_uint as uint32_t,
    );
    i = 0 as uint32_t;
    while i < 81 as uint32_t {
        pll_storage.0.words[(3 as uint32_t).wrapping_mul(i) as usize] =
            i | i << 8 as ::core::ffi::c_int;
        pll_storage.0.words[(3 as uint32_t).wrapping_mul(i).wrapping_add(1 as uint32_t) as usize] =
            0 as uint32_t;
        pll_storage.0.words[(3 as uint32_t).wrapping_mul(i).wrapping_add(2 as uint32_t) as usize] =
            0 as uint32_t;
        i = i.wrapping_add(1);
    }
    ::core::ptr::write_volatile(
        (0x2fc88 as ::core::ffi::c_uint as *mut uint32_t),
        &raw mut pll_storage.0.words as *mut uint32_t as uintptr_t as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2fd98 as ::core::ffi::c_uint as *mut uint32_t),
        0 as uint32_t,
    );
    i = 0 as uint32_t;
    while i < 128 as uint32_t {
        ::core::ptr::write_volatile(
            (0x2fd9c as ::core::ffi::c_uint as *mut uint32_t),
            ble_rf_agc[i as usize],
        );
        i = i.wrapping_add(1);
    }
    ::core::ptr::write_volatile(
        (0x2fc20 as ::core::ffi::c_uint as *mut uint32_t),
        0 as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2fd80 as ::core::ffi::c_uint as *mut uint32_t),
        0xf0000 as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile(
        ((0x2fd84 as ::core::ffi::c_uint)
            .wrapping_add((4 as ::core::ffi::c_uint).wrapping_mul(0 as ::core::ffi::c_uint))
            as *mut uint32_t),
        0x1872bf14 as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile(
        ((0x2fd84 as ::core::ffi::c_uint)
            .wrapping_add((4 as ::core::ffi::c_uint).wrapping_mul(1 as ::core::ffi::c_uint))
            as *mut uint32_t),
        0x1872bf55 as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile(
        ((0x2fd84 as ::core::ffi::c_uint)
            .wrapping_add((4 as ::core::ffi::c_uint).wrapping_mul(2 as ::core::ffi::c_uint))
            as *mut uint32_t),
        0x1872bf00 as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile(
        ((0x2fd84 as ::core::ffi::c_uint)
            .wrapping_add((4 as ::core::ffi::c_uint).wrapping_mul(3 as ::core::ffi::c_uint))
            as *mut uint32_t),
        0 as uint32_t,
    );
    ::core::ptr::write_volatile(
        ((0x2fd84 as ::core::ffi::c_uint)
            .wrapping_add((4 as ::core::ffi::c_uint).wrapping_mul(4 as ::core::ffi::c_uint))
            as *mut uint32_t),
        0 as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2fd80 as ::core::ffi::c_uint as *mut uint32_t),
        0xf0001 as ::core::ffi::c_uint as uint32_t,
    );
    let fresh77 = (0x2fc7c as ::core::ffi::c_uint as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh77,
        (::core::ptr::read_volatile::<uint32_t>(fresh77 as *const uint32_t) as ::core::ffi::c_uint
            | 1 as ::core::ffi::c_uint) as uint32_t as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2fc48 as ::core::ffi::c_uint as *mut uint32_t),
        0xb9 as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2fc00 as ::core::ffi::c_uint as *mut uint32_t),
        0xffd144 as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2fc04 as ::core::ffi::c_uint as *mut uint32_t),
        0x4e143cdf as ::core::ffi::c_uint as uint32_t,
    );
    let mut c08: uint32_t = 0x3100000 as uint32_t;
    let mut c10: uint32_t = 0x80008080 as uint32_t;
    if fm1_rf_cal_on as ::core::ffi::c_int != 0 && fm1_rfc_trimmed as ::core::ffi::c_int != 0 {
        fm1_rf_cal_bt_trims(
            &raw mut fm1_rfc_x187 as *mut uint8_t as *const uint8_t,
            &raw mut c08,
            &raw mut c10,
        );
    }
    ::core::ptr::write_volatile((0x2fc08 as ::core::ffi::c_uint as *mut uint32_t), c08);
    ::core::ptr::write_volatile(
        (0x2fc0c as ::core::ffi::c_uint as *mut uint32_t),
        0x80808080 as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile((0x2fc10 as ::core::ffi::c_uint as *mut uint32_t), c10);
    ::core::ptr::write_volatile(
        (0x2fc14 as ::core::ffi::c_uint as *mut uint32_t),
        0x80 as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2fc18 as ::core::ffi::c_uint as *mut uint32_t),
        0 as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2fc1c as ::core::ffi::c_uint as *mut uint32_t),
        0 as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2fc20 as ::core::ffi::c_uint as *mut uint32_t),
        0x36555537 as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2fc24 as ::core::ffi::c_uint as *mut uint32_t),
        0x34041 as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2fc28 as ::core::ffi::c_uint as *mut uint32_t),
        0x5c000 as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2fc98 as ::core::ffi::c_uint as *mut uint32_t),
        0x2360236 as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2fc9c as ::core::ffi::c_uint as *mut uint32_t),
        0x36360008 as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2fca0 as ::core::ffi::c_uint as *mut uint32_t),
        0x3636 as ::core::ffi::c_uint as uint32_t,
    );
    fm1_ble_rf_section(15 as uint32_t);
}
unsafe extern "C" fn fm1_ble_bb_init(mut base: uint32_t, mut size: uint32_t) {
    let fresh78 = (0x2fc80 as ::core::ffi::c_uint as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh78,
        (::core::ptr::read_volatile::<uint32_t>(fresh78 as *const uint32_t) as ::core::ffi::c_uint
            | 1 as ::core::ffi::c_uint) as uint32_t as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x28000 as ::core::ffi::c_uint as *mut uint32_t),
        1 as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x28034 as ::core::ffi::c_uint as *mut uint32_t),
        0xa01 as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile((0x2fc84 as ::core::ffi::c_uint as *mut uint32_t), base);
    ::core::ptr::write_volatile(
        (0x2fcbc as ::core::ffi::c_uint as *mut uint32_t),
        base.wrapping_add(size),
    );
    let fresh79 = (0x28000 as ::core::ffi::c_uint as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh79,
        (::core::ptr::read_volatile::<uint32_t>(fresh79 as *const uint32_t) as ::core::ffi::c_uint
            | 0x2000 as ::core::ffi::c_uint) as uint32_t as uint32_t,
    );
    let fresh80 = (0x28000 as ::core::ffi::c_uint as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh80,
        (::core::ptr::read_volatile::<uint32_t>(fresh80 as *const uint32_t) as ::core::ffi::c_uint
            | 0x4000 as ::core::ffi::c_uint) as uint32_t as uint32_t,
    );
    let fresh81 = (0x28000 as ::core::ffi::c_uint as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh81,
        (::core::ptr::read_volatile::<uint32_t>(fresh81 as *const uint32_t) as ::core::ffi::c_uint
            & !(0x10 as ::core::ffi::c_uint)) as uint32_t as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x28008 as ::core::ffi::c_uint as *mut uint32_t),
        ::core::ptr::read_volatile(0x28008 as ::core::ffi::c_uint as *mut uint32_t)
            & !(0x3ff as uint32_t)
            | 70 as uint32_t,
    );
    let fresh82 = (0x28008 as ::core::ffi::c_uint as *mut uint32_t);
    ::core::ptr::write_volatile(
        fresh82,
        (::core::ptr::read_volatile::<uint32_t>(fresh82 as *const uint32_t) as ::core::ffi::c_uint
            | 0xf000 as ::core::ffi::c_uint) as uint32_t as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2800c as ::core::ffi::c_uint as *mut uint32_t),
        70 as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x28010 as ::core::ffi::c_uint as *mut uint32_t),
        (62 as ::core::ffi::c_uint | (62 as ::core::ffi::c_uint) << 8 as ::core::ffi::c_int)
            as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x28014 as ::core::ffi::c_uint as *mut uint32_t),
        30 as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x28018 as ::core::ffi::c_uint as *mut uint32_t),
        (20 as ::core::ffi::c_uint | (20 as ::core::ffi::c_uint) << 8 as ::core::ffi::c_int)
            as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x28028 as ::core::ffi::c_uint as *mut uint32_t),
        0 as uint32_t,
    );
    ::core::ptr::write_volatile(
        (0x2804c as ::core::ffi::c_uint as *mut uint32_t),
        0 as uint32_t,
    );
}
unsafe extern "C" fn fm1_ble_irqs_hold(mut hold: ::core::ffi::c_int) {
    static mut irq: [uint8_t; 2] = [
        FM1_IRQ_BLE_EVENT as ::core::ffi::c_int as uint8_t,
        FM1_IRQ_BLE_RX as ::core::ffi::c_int as uint8_t,
    ];
    let mut i: uint32_t = 0;
    i = 0 as uint32_t;
    while i < 2 as uint32_t {
        let mut bit: uint32_t = (1 as uint32_t)
            << (irq[i as usize] as ::core::ffi::c_uint & 7 as ::core::ffi::c_uint)
                .wrapping_mul(4 as ::core::ffi::c_uint);
        if hold != 0 {
            let fresh85 = ((0x1eef100 as ::core::ffi::c_uint).wrapping_add(
                (4 as ::core::ffi::c_uint).wrapping_mul(
                    (irq[i as usize] as ::core::ffi::c_int >> 3 as ::core::ffi::c_int)
                        as ::core::ffi::c_uint,
                ),
            ) as *mut uint32_t);
            ::core::ptr::write_volatile(
                fresh85,
                ::core::ptr::read_volatile::<uint32_t>(fresh85 as *const uint32_t) & !bit,
            );
        } else {
            let fresh86 = ((0x1eef100 as ::core::ffi::c_uint).wrapping_add(
                (4 as ::core::ffi::c_uint).wrapping_mul(
                    (irq[i as usize] as ::core::ffi::c_int >> 3 as ::core::ffi::c_int)
                        as ::core::ffi::c_uint,
                ),
            ) as *mut uint32_t);
            ::core::ptr::write_volatile(
                fresh86,
                ::core::ptr::read_volatile::<uint32_t>(fresh86 as *const uint32_t) | bit,
            );
        }
        i = i.wrapping_add(1);
    }
}
unsafe extern "C" fn fm1_ble_irq_attach(mut prio: uint32_t) {
    fm1_irq_attach(
        FM1_IRQ_BLE_EVENT as ::core::ffi::c_int as uint32_t,
        Some(isr_ble_event as unsafe extern "C" fn() -> ()),
        prio,
    );
    fm1_irq_attach(
        FM1_IRQ_BLE_RX as ::core::ffi::c_int as uint32_t,
        Some(isr_ble_rx as unsafe extern "C" fn() -> ()),
        prio,
    );
}
static mut rfs: uint8_t = 0;
unsafe extern "C" fn rfs_rf_up(
    mut x106: *const uint8_t,
    mut x107: *const uint8_t,
    mut x108: *const uint8_t,
    mut x187: *const uint8_t,
) -> ::core::ffi::c_int {
    if rfs as ::core::ffi::c_int & RFS_RF as ::core::ffi::c_int != 0 {
        return 0 as ::core::ffi::c_int;
    }
    fm1_ble_rf_init(x106, x107, x108, x187);
    rfs = (rfs as ::core::ffi::c_int | RFS_RF as ::core::ffi::c_int) as uint8_t;
    return 1 as ::core::ffi::c_int;
}
unsafe extern "C" fn rfs_le_ble(mut base: uint32_t, mut size: uint32_t) {
    fm1_ble_bb_init(base, size);
    rfs = (rfs as ::core::ffi::c_int | RFS_LE_BLE as ::core::ffi::c_int) as uint8_t;
}
#[cfg_attr(fm1, unsafe(link_section = ".fm1_stage"))]
static mut bb_storage: ble_bb_storage = ble_bb_storage(ble_bb_storage_Inner {
    block: ble_bb {
        inst: [0; 8],
        sw: [0; 48],
        cb: ble_cb {
            anchor: 0,
            bitoff: 0,
            advidx: 0,
            format: 0,
            optcntl: 0,
            bdaddr: [0; 2],
            txtog: 0,
            rxtog: 0,
            txptr: [0; 2],
            txahdr: [0; 2],
            txdhdr: [0; 2],
            rxptr: [0; 2],
            wincntl: [0; 2],
            rxahdr: [0; 2],
            rxdhdr: [0; 2],
            chmap: [0; 3],
            lastchmap: 0,
            rxmaxbuf: 0,
            rxstat: [0; 2],
            filtercntl: 0,
            whitelist: [0; 3],
            crcword: [0; 2],
            widen: [0; 2],
            targetadr: [0; 3],
            localadr: [0; 3],
            evtcount: 0,
            rxbit: 0,
            ifscnt: 0,
            rfpriostat: 0,
            rfpriocntl: 0,
            intframe: 0,
            txbufcntl: [0; 2],
            rxbufcntl: [0; 2],
            frq_idx0: [0; 40],
            frq_idx1: [0; 40],
            frq_tbl0: [0; 40],
            frq_tbl1: [0; 40],
            ext: [0; 5],
            wincntl2: 0,
            ext2: [0; 3],
            unused: [0; 3],
            tx_pwer: 0,
            rx_gain0: 0,
            tx_set: 0,
            rx_set: 0,
            pll_comp: 0,
            mdm_set: 0,
            rssi: [0; 4],
            anl_out: 0,
        },
        rx: [C2RustUnnamed_6 { buf: [0; 284] }; 2],
        tx: [C2RustUnnamed_5 { buf: [0; 276] }; 2],
    },
});
static mut drv: C2RustUnnamed_0 = C2RustUnnamed_0 {
    state: 0,
    r#gen: 0,
    rx_next: 0,
    rx_sn: 0,
    rx_seen: 0,
    rx_any: 0,
    win_wide: 0,
    upd: 0,
    sca: 0,
    interval: 0,
    last_evt: 0,
    wide_from: 0,
    upd_instant: 0,
    chm_instant: 0,
    widening: 0,
    u: ble_hw_conn_upd {
        win_size: 0,
        win_offset: 0,
        interval: 0,
        latency: 0,
        timeout: 0,
        instant: 0,
    },
    chm: [0; 5],
    adv: ble_hw_adv {
        adv: ::core::ptr::null::<uint8_t>(),
        adv_len: 0,
        scan_rsp: ::core::ptr::null::<uint8_t>(),
        scan_rsp_len: 0,
        interval: 0,
        channels: 0,
    },
    t_conn: 0,
    tx_rec: [0; 2],
    tx_md: [0; 2],
    tx_at: [0; 2],
    t_us: 0,
    scan_ch: 0,
    scan_active: 0,
    bo_count: 0,
    bo_sent: 0,
    bo_succ: 0,
    bo_fail: 0,
    bo_upper: 0,
    scan_evts: 0,
    master: 0,
    init_hit: 0,
    init_own_rand: 0,
    init_peer_rand: 0,
    init_own: [0; 6],
    init_peer: [0; 6],
    init_t_hit: 0,
    init_t0: 0,
    ic: ble_hw_conn {
        aa: 0,
        crc_init: 0,
        win_size: 0,
        win_offset: 0,
        interval: 0,
        latency: 0,
        timeout: 0,
        chm: [0; 5],
        hop: 0,
        sca: 0,
    },
};
static mut ble_hw_stat: ble_hw_stats = ble_hw_stats {
    events: 0,
    rx: 0,
    rx_repeat: 0,
    rx_error: 0,
    tx: 0,
    acked: 0,
    connects: 0,
    late_instant: 0,
    isr_max_ticks: 0,
};
static mut hwd: C2RustUnnamed = C2RustUnnamed {
    base: 0,
    us: 0,
    isr_t0: 0,
    conn_t0: 0,
    first_rx: 0,
    c3_seen: 0,
};
unsafe extern "C" fn ble_hw_diag_now() -> uint32_t {
    let mut d: uint32_t = fm1_ticks()
        .wrapping_sub(hwd.base)
        .wrapping_div(24 as uint32_t);
    hwd.base = (hwd.base as ::core::ffi::c_uint)
        .wrapping_add(d.wrapping_mul(24 as uint32_t) as ::core::ffi::c_uint)
        as uint32_t as uint32_t;
    hwd.us = hwd.us.wrapping_add(d);
    return hwd.us;
}
unsafe extern "C" fn hw_stop(mut path: uint8_t, mut max_us: uint32_t) {
    let mut us: uint32_t = 0;
    ::core::ptr::write_volatile(
        &raw mut fm1_ble_bc.stop as *mut uint32_t,
        0x5d000000 as uint32_t | (path as uint32_t) << 16 as ::core::ffi::c_int,
    );
    us = fm1_ble_link_stop(0 as uint32_t, max_us);
    ::core::ptr::write_volatile(
        &raw mut fm1_ble_bc.stop as *mut uint32_t,
        0x5e000000 as uint32_t
            | (path as uint32_t) << 16 as ::core::ffi::c_int
            | (if us > 0xffff as uint32_t {
                0xffff as uint32_t
            } else {
                us
            }),
    );
    us >= max_us;
    us >= 50 as uint32_t || us >= max_us;
}
unsafe extern "C" fn hw_cpy(mut d: *mut uint8_t, mut s: *const uint8_t, mut n: uint32_t) {
    loop {
        let fresh18 = n;
        n = n.wrapping_sub(1);
        if !(fresh18 != 0) {
            break;
        }
        let fresh19 = s;
        s = s.offset(1);
        let fresh20 = d;
        d = d.offset(1);
        *fresh20 = *fresh19;
    }
}
unsafe extern "C" fn ble_hw_time_us() -> uint32_t {
    let mut t: uint32_t = ble_hw_diag_now();
    drv.t_us = t;
    drv.t_conn = (drv.state as ::core::ffi::c_int == HW_CONN as ::core::ffi::c_int)
        as ::core::ffi::c_int as uint8_t;
    return t;
}
unsafe extern "C" fn ble_hw_rand(mut out: *mut uint8_t, mut n: uint8_t) {
    while n != 0 {
        let mut r: uint32_t = fm1_ble_rng32();
        let mut k: uint32_t = 0;
        k = 0 as uint32_t;
        while k < 4 as uint32_t && n as ::core::ffi::c_int != 0 {
            let fresh23 = out;
            out = out.offset(1);
            *fresh23 = r as uint8_t;
            k = k.wrapping_add(1);
            n = n.wrapping_sub(1);
            r >>= 8 as ::core::ffi::c_int;
        }
    }
}
unsafe extern "C" fn cb_rfprio(mut p: uint16_t) {
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rfpriostat as *mut uint16_t,
        p,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rfpriocntl as *mut uint16_t,
        p,
    );
}
unsafe extern "C" fn hw_freq(mut i: uint32_t) -> uint8_t {
    if i == 37 as uint32_t {
        return 0 as uint8_t;
    }
    if i == 38 as uint32_t {
        return 24 as uint8_t;
    }
    if i == 39 as uint32_t {
        return 78 as uint8_t;
    }
    return (if i <= 10 as uint32_t {
        (2 as uint32_t).wrapping_mul(i.wrapping_add(1 as uint32_t))
    } else {
        (2 as uint32_t)
            .wrapping_mul(i.wrapping_add(1 as uint32_t))
            .wrapping_add(2 as uint32_t)
    }) as uint8_t;
}
unsafe extern "C" fn cb_channels(mut chm: *const uint8_t) {
    let mut i: uint32_t = 0;
    let mut used: uint32_t = 0 as uint32_t;
    i = 0 as uint32_t;
    while i < 40 as uint32_t {
        ::core::ptr::write_volatile(
            &raw mut bb_storage.0.block.cb.frq_idx0[i as usize] as *mut uint8_t,
            i as uint8_t,
        );
        ::core::ptr::write_volatile(
            &raw mut bb_storage.0.block.cb.frq_tbl0[i as usize] as *mut uint8_t,
            hw_freq(i),
        );
        i = i.wrapping_add(1);
    }
    i = 0 as uint32_t;
    while i < 37 as uint32_t {
        if (*chm.offset((i >> 3 as ::core::ffi::c_int) as isize) as ::core::ffi::c_int
            >> (i & 7 as uint32_t)) as ::core::ffi::c_uint
            & 1 as ::core::ffi::c_uint
            != 0
        {
            ::core::ptr::write_volatile(
                &raw mut bb_storage.0.block.cb.frq_idx1[used as usize] as *mut uint8_t,
                i as uint8_t,
            );
            ::core::ptr::write_volatile(
                &raw mut bb_storage.0.block.cb.frq_tbl1[used as usize] as *mut uint8_t,
                hw_freq(i),
            );
            used = used.wrapping_add(1);
        }
        i = i.wrapping_add(1);
    }
    i = used;
    while i < 40 as uint32_t {
        ::core::ptr::write_volatile(
            &raw mut bb_storage.0.block.cb.frq_idx1[i as usize] as *mut uint8_t,
            (if i >= 37 as uint32_t {
                i
            } else {
                0 as uint32_t
            }) as uint8_t,
        );
        ::core::ptr::write_volatile(
            &raw mut bb_storage.0.block.cb.frq_tbl1[i as usize] as *mut uint8_t,
            (if i >= 37 as uint32_t {
                hw_freq(i) as ::core::ffi::c_uint
            } else {
                0 as ::core::ffi::c_uint
            }) as uint8_t,
        );
        i = i.wrapping_add(1);
    }
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.chmap[0 as ::core::ffi::c_int as usize] as *mut uint16_t,
        (*chm.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
            | (*chm.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_int)
                << 8 as ::core::ffi::c_int) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.chmap[1 as ::core::ffi::c_int as usize] as *mut uint16_t,
        (*chm.offset(2 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
            | (*chm.offset(3 as ::core::ffi::c_int as isize) as ::core::ffi::c_int)
                << 8 as ::core::ffi::c_int) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.chmap[2 as ::core::ffi::c_int as usize] as *mut uint16_t,
        (*chm.offset(4 as ::core::ffi::c_int as isize) as uint32_t & 0x1f as uint32_t
            | used << 5 as ::core::ffi::c_int) as uint16_t,
    );
}
unsafe extern "C" fn hw_widening(mut interval: uint16_t, mut sca: uint8_t) -> uint32_t {
    static mut PPM: [uint16_t; 8] = [
        500 as ::core::ffi::c_int as uint16_t,
        250 as ::core::ffi::c_int as uint16_t,
        150 as ::core::ffi::c_int as uint16_t,
        100 as ::core::ffi::c_int as uint16_t,
        75 as ::core::ffi::c_int as uint16_t,
        50 as ::core::ffi::c_int as uint16_t,
        30 as ::core::ffi::c_int as uint16_t,
        20 as ::core::ffi::c_int as uint16_t,
    ];
    let mut w: uint32_t = (2 as uint32_t).wrapping_add(
        (2 as uint32_t).wrapping_mul(
            (interval as uint32_t)
                .wrapping_mul(1250 as uint32_t)
                .wrapping_mul(
                    (PPM[(sca as ::core::ffi::c_uint & 7 as ::core::ffi::c_uint) as usize]
                        as uint32_t)
                        .wrapping_add(200 as uint32_t),
                )
                .wrapping_add(999999 as uint32_t)
                .wrapping_div(1000000 as uint32_t),
        ),
    );
    return if w < 16 as uint32_t {
        16 as uint32_t
    } else {
        w
    };
}
unsafe extern "C" fn cb_widen(mut us: uint32_t) {
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.widen[0 as ::core::ffi::c_int as usize] as *mut uint16_t,
        us.wrapping_div(625 as uint32_t) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.widen[1 as ::core::ffi::c_int as usize] as *mut uint16_t,
        (0x5000 as uint32_t | us.wrapping_rem(625 as uint32_t)) as uint16_t,
    );
}
unsafe extern "C" fn cb_window(mut us: uint32_t) {
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.wincntl[0 as ::core::ffi::c_int as usize] as *mut uint16_t,
        us as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.wincntl[1 as ::core::ffi::c_int as usize] as *mut uint16_t,
        (us >> 16 as ::core::ffi::c_int) as uint16_t,
    );
}
unsafe extern "C" fn hw_link_open() {
    static mut ALL: [uint8_t; 5] = [
        0xff as ::core::ffi::c_int as uint8_t,
        0xff as ::core::ffi::c_int as uint8_t,
        0xff as ::core::ffi::c_int as uint8_t,
        0xff as ::core::ffi::c_int as uint8_t,
        0x1f as ::core::ffi::c_int as uint8_t,
    ];
    let mut c: uint32_t = 0;
    let mut p: *mut uint8_t = &raw mut bb_storage.0.block.sw as *mut uint8_t;
    fm1_ble_step(FM1_BLE_STEP_LINK_STOP as ::core::ffi::c_int as uint32_t);
    hw_stop(BDS_OPEN as ::core::ffi::c_int as uint8_t, 200 as uint32_t);
    fm1_ble_step(FM1_BLE_STEP_LINK_OPEN as ::core::ffi::c_int as uint32_t);
    c = 0 as uint32_t;
    while c <= 16 as uint32_t {
        fm1_ble_col_wr(0 as uint32_t, c, 0 as uint32_t);
        c = c.wrapping_add(1);
    }
    fm1_ble_col_wr(0 as uint32_t, 14 as uint32_t, 0 as uint32_t);
    c = 0 as uint32_t;
    while c < ::core::mem::size_of::<[uint8_t; 48]>() as uint32_t {
        *p.offset(c as isize) = 0 as uint8_t;
        c = c.wrapping_add(1);
    }
    let mut q: *mut uint8_t = &raw mut bb_storage.0.block.cb as *mut uint8_t;
    c = 0 as uint32_t;
    while c < ::core::mem::size_of::<ble_cb>() as uint32_t {
        ::core::ptr::write_volatile(q.offset(c as isize), 0 as uint8_t);
        c = c.wrapping_add(1);
    }
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.inst[0 as ::core::ffi::c_uint as usize] as *mut uint16_t,
        (0x8000 as ::core::ffi::c_uint
            | (&raw mut bb_storage.0.block.cb as uintptr_t)
                .wrapping_sub(&raw mut bb_storage.0.block as uintptr_t) as uint16_t
                as ::core::ffi::c_uint) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.anchor as *mut uint16_t,
        0 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.bitoff as *mut uint16_t,
        0 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.advidx as *mut uint16_t,
        0xd388 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.widen[0 as ::core::ffi::c_int as usize] as *mut uint16_t,
        0 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.widen[1 as ::core::ffi::c_int as usize] as *mut uint16_t,
        0x51e7 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.bdaddr[0 as ::core::ffi::c_int as usize] as *mut uint16_t,
        0xbed6 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.bdaddr[1 as ::core::ffi::c_int as usize] as *mut uint16_t,
        0x8e89 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.crcword[0 as ::core::ffi::c_int as usize] as *mut uint16_t,
        0x5555 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.crcword[1 as ::core::ffi::c_int as usize] as *mut uint16_t,
        0x55 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl as *mut uint16_t,
        0x28 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl as *mut uint16_t,
        (::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.optcntl as *const uint16_t,
        ) as ::core::ffi::c_uint
            | 0x200 as ::core::ffi::c_uint) as uint16_t as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txptr[0 as ::core::ffi::c_int as usize] as *mut uint16_t,
        ((&raw mut (*(&raw mut bb_storage.0.block.tx as *mut C2RustUnnamed_5)
            .offset(0 as ::core::ffi::c_int as isize))
        .buf as *mut uint8_t)
            .offset(20 as ::core::ffi::c_uint as isize) as uintptr_t)
            .wrapping_sub(&raw mut bb_storage.0.block as uintptr_t) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txptr[1 as ::core::ffi::c_int as usize] as *mut uint16_t,
        ((&raw mut (*(&raw mut bb_storage.0.block.tx as *mut C2RustUnnamed_5)
            .offset(1 as ::core::ffi::c_int as isize))
        .buf as *mut uint8_t)
            .offset(20 as ::core::ffi::c_uint as isize) as uintptr_t)
            .wrapping_sub(&raw mut bb_storage.0.block as uintptr_t) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.intframe as *mut uint16_t,
        (::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.intframe as *const uint16_t,
        ) as ::core::ffi::c_uint
            | 2 as ::core::ffi::c_uint) as uint16_t as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.intframe as *mut uint16_t,
        (::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.intframe as *const uint16_t,
        ) as ::core::ffi::c_uint
            | 4 as ::core::ffi::c_uint) as uint16_t as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxbufcntl[0 as ::core::ffi::c_int as usize] as *mut uint8_t,
        (::core::ptr::read_volatile::<uint8_t>(
            &raw const bb_storage.0.block.cb.rxbufcntl[0 as ::core::ffi::c_int as usize]
                as *const uint8_t,
        ) as ::core::ffi::c_int
            & !(1 as ::core::ffi::c_uint) as uint8_t as ::core::ffi::c_int) as uint8_t
            as uint8_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxbufcntl[1 as ::core::ffi::c_int as usize] as *mut uint8_t,
        (::core::ptr::read_volatile::<uint8_t>(
            &raw const bb_storage.0.block.cb.rxbufcntl[1 as ::core::ffi::c_int as usize]
                as *const uint8_t,
        ) as ::core::ffi::c_int
            & !(1 as ::core::ffi::c_uint) as uint8_t as ::core::ffi::c_int) as uint8_t
            as uint8_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.tx_pwer as *mut uint32_t,
        0x16 as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.tx_set as *mut uint32_t,
        0x16 as ::core::ffi::c_uint as uint32_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.pll_comp as *mut uint32_t,
        0 as uint32_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rfpriocntl as *mut uint16_t,
        0x101 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rfpriostat as *mut uint16_t,
        1 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txtog as *mut uint16_t,
        0 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxtog as *mut uint16_t,
        0 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txahdr[1 as ::core::ffi::c_int as usize] as *mut uint16_t,
        0 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txahdr[0 as ::core::ffi::c_int as usize] as *mut uint16_t,
        ::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.txahdr[1 as ::core::ffi::c_int as usize]
                as *const uint16_t,
        ),
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txdhdr[1 as ::core::ffi::c_int as usize] as *mut uint16_t,
        1 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txdhdr[0 as ::core::ffi::c_int as usize] as *mut uint16_t,
        ::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.txdhdr[1 as ::core::ffi::c_int as usize]
                as *const uint16_t,
        ),
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxmaxbuf as *mut uint16_t,
        255 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.ifscnt as *mut uint16_t,
        0x8295 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.filtercntl as *mut uint16_t,
        0 as uint16_t,
    );
    cb_channels(&raw const ALL as *const uint8_t);
}
unsafe extern "C" fn hw_rx_wipe(mut b: uint32_t) {
    let mut p: *mut uint8_t = (&raw mut (*(&raw mut bb_storage.0.block.rx as *mut C2RustUnnamed_6)
        .offset(b as isize))
    .buf as *mut uint8_t)
        .offset((20 as ::core::ffi::c_uint).wrapping_sub(2 as ::core::ffi::c_uint) as isize)
        as *mut uint8_t;
    let mut i: uint32_t = 0;
    i = 0 as uint32_t;
    while i < 40 as uint32_t {
        *p.offset(i as isize) = 0 as uint8_t;
        i = i.wrapping_add(1);
    }
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxahdr[b as usize] as *mut uint16_t,
        0 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxdhdr[b as usize] as *mut uint16_t,
        0 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxstat[b as usize] as *mut uint16_t,
        0 as uint16_t,
    );
}
unsafe extern "C" fn hw_adv_buffer(mut b: uint32_t, mut pdu: *const uint8_t, mut len: uint8_t) {
    let mut n: uint8_t =
        (len as ::core::ffi::c_uint).wrapping_sub(2 as ::core::ffi::c_uint) as uint8_t;
    hw_cpy(
        (&raw mut (*(&raw mut bb_storage.0.block.tx as *mut C2RustUnnamed_5)
            .offset(b as isize))
            .buf as *mut uint8_t)
            .offset(20 as ::core::ffi::c_uint as isize),
        pdu.offset(2 as ::core::ffi::c_int as isize),
        n as uint32_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txahdr[b as usize] as *mut uint16_t,
        (*pdu.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
            & 0xf as ::core::ffi::c_uint
            | ((*pdu.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
                >> 6 as ::core::ffi::c_int) as ::core::ffi::c_uint
                & 3 as ::core::ffi::c_uint)
                << 4 as ::core::ffi::c_int) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txdhdr[b as usize] as *mut uint16_t,
        ((n as ::core::ffi::c_int) << 8 as ::core::ffi::c_int) as uint16_t,
    );
}
unsafe extern "C" fn hw_adv_program() {
    let mut a: *const ble_hw_adv = &raw mut drv.adv;
    let mut adva: *const uint8_t = (*a).adv.offset(2 as ::core::ffi::c_int as isize);
    hw_link_open();
    fm1_ble_step(FM1_BLE_STEP_ADV_PROG as ::core::ffi::c_int as uint32_t);
    cb_rfprio(26 as uint16_t);
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.crcword[0 as ::core::ffi::c_int as usize] as *mut uint16_t,
        0x5555 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.crcword[1 as ::core::ffi::c_int as usize] as *mut uint16_t,
        0x55 as uint16_t,
    );
    cb_window(50 as uint32_t);
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.wincntl2 as *mut uint16_t,
        50 as uint16_t,
    );
    fm1_ble_col_wr(0 as uint32_t, 1 as uint32_t, (*a).interval as uint32_t);
    fm1_ble_col_wr(
        0 as uint32_t,
        15 as uint32_t,
        0x8000 as uint32_t | (*a).interval as uint32_t >> 16 as ::core::ffi::c_int,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.filtercntl as *mut uint16_t,
        0 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.advidx as *mut uint16_t,
        ((3 as ::core::ffi::c_uint) << 14 as ::core::ffi::c_int | 1250 as ::core::ffi::c_uint)
            as uint16_t,
    );
    fm1_ble_col_wr(0 as uint32_t, 8 as uint32_t, 0xc000 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 6 as uint32_t, 0x41a5 as uint32_t);
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxptr[0 as ::core::ffi::c_int as usize] as *mut uint16_t,
        ((&raw mut (*(&raw mut bb_storage.0.block.rx as *mut C2RustUnnamed_6)
            .offset(0 as ::core::ffi::c_int as isize))
        .buf as *mut uint8_t)
            .offset(20 as ::core::ffi::c_uint as isize) as uintptr_t)
            .wrapping_sub(&raw mut bb_storage.0.block as uintptr_t) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxptr[1 as ::core::ffi::c_int as usize] as *mut uint16_t,
        ((&raw mut (*(&raw mut bb_storage.0.block.rx as *mut C2RustUnnamed_6)
            .offset(1 as ::core::ffi::c_int as isize))
        .buf as *mut uint8_t)
            .offset(20 as ::core::ffi::c_uint as isize) as uintptr_t)
            .wrapping_sub(&raw mut bb_storage.0.block as uintptr_t) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxbufcntl[0 as ::core::ffi::c_int as usize] as *mut uint8_t,
        (::core::ptr::read_volatile::<uint8_t>(
            &raw const bb_storage.0.block.cb.rxbufcntl[0 as ::core::ffi::c_int as usize]
                as *const uint8_t,
        ) as ::core::ffi::c_int
            & !(1 as ::core::ffi::c_uint) as uint8_t as ::core::ffi::c_int) as uint8_t
            as uint8_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxbufcntl[1 as ::core::ffi::c_int as usize] as *mut uint8_t,
        (::core::ptr::read_volatile::<uint8_t>(
            &raw const bb_storage.0.block.cb.rxbufcntl[1 as ::core::ffi::c_int as usize]
                as *const uint8_t,
        ) as ::core::ffi::c_int
            & !(1 as ::core::ffi::c_uint) as uint8_t as ::core::ffi::c_int) as uint8_t
            as uint8_t,
    );
    hw_rx_wipe(0 as uint32_t);
    hw_rx_wipe(1 as uint32_t);
    drv.rx_next = 0 as uint8_t;
    hw_adv_buffer(0 as uint32_t, (*a).adv, (*a).adv_len);
    hw_adv_buffer(1 as uint32_t, (*a).scan_rsp, (*a).scan_rsp_len);
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txtog as *mut uint16_t,
        0 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl as *mut uint16_t,
        (::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.optcntl as *const uint16_t,
        ) as ::core::ffi::c_int
            & !(0x10 as ::core::ffi::c_uint) as uint16_t as ::core::ffi::c_int) as uint16_t
            as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.localadr[0 as ::core::ffi::c_int as usize] as *mut uint16_t,
        (*adva.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
            | (*adva.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_int)
                << 8 as ::core::ffi::c_int) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.localadr[1 as ::core::ffi::c_int as usize] as *mut uint16_t,
        (*adva.offset(2 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
            | (*adva.offset(3 as ::core::ffi::c_int as isize) as ::core::ffi::c_int)
                << 8 as ::core::ffi::c_int) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.localadr[2 as ::core::ffi::c_int as usize] as *mut uint16_t,
        (*adva.offset(4 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
            | (*adva.offset(5 as ::core::ffi::c_int as isize) as ::core::ffi::c_int)
                << 8 as ::core::ffi::c_int) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.format as *mut uint16_t,
        0xc as uint16_t,
    );
    fm1_csync();
    fm1_ble_col_wr(0 as uint32_t, 2 as uint32_t, 0x2000 as uint32_t);
    fm1_ble_link_irqs_on(0 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 7 as uint32_t, 0 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 0 as uint32_t, 0 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 14 as uint32_t, 0 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 0 as uint32_t, 0 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 14 as uint32_t, 0x8000 as uint32_t);
    drv.state = HW_ADV as ::core::ffi::c_int as uint8_t;
    drv.r#gen = drv.r#gen.wrapping_add(1);
    fm1_ble_step(FM1_BLE_STEP_ADV_STARTED as ::core::ffi::c_int as uint32_t);
}
unsafe extern "C" fn ble_hw_adv_start(mut a: *const ble_hw_adv) {
    drv.adv = *a;
    hw_adv_program();
}
unsafe extern "C" fn ble_hw_adv_stop() {
    hw_stop(
        (if drv.state as ::core::ffi::c_int == HW_CONN as ::core::ffi::c_int {
            BDS_CONN as ::core::ffi::c_int
        } else {
            BDS_ADV as ::core::ffi::c_int
        }) as uint8_t,
        if drv.state as ::core::ffi::c_int == HW_CONN as ::core::ffi::c_int {
            3000 as uint32_t
        } else {
            (60 as ::core::ffi::c_uint as uint32_t)
                .wrapping_mul(625 as uint32_t)
                .wrapping_add(2500 as uint32_t)
        },
    );
    drv.state = HW_OFF as ::core::ffi::c_int as uint8_t;
    drv.r#gen = drv.r#gen.wrapping_add(1);
}
unsafe extern "C" fn hw_scan_backoff_reset() {
    drv.bo_upper = 1 as uint16_t;
    drv.bo_count = 1 as uint8_t;
    drv.bo_fail = 0 as uint8_t;
    drv.bo_succ = drv.bo_fail;
    drv.bo_sent = drv.bo_succ;
}
unsafe extern "C" fn ble_hw_scan_start(mut s: *const ble_hw_scan) {
    let mut iv: uint32_t = (*s).interval as uint32_t;
    let mut win: uint32_t = (*s).window as uint32_t;
    let mut b: uint32_t = 0;
    let mut i: uint32_t = 0;
    hw_link_open();
    cb_rfprio(17 as uint16_t);
    fm1_ble_col_wr(0 as uint32_t, 8 as uint32_t, 0 as uint32_t);
    if win.wrapping_add(4 as uint32_t) > iv {
        if iv > 4 as uint32_t {
            win = iv.wrapping_sub(4 as uint32_t);
        } else {
            iv = 5 as ::core::ffi::c_uint as uint32_t;
            win = 1 as ::core::ffi::c_uint as uint32_t;
        }
    }
    cb_window(win.wrapping_mul(625 as uint32_t));
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.wincntl2 as *mut uint16_t,
        50 as uint16_t,
    );
    fm1_ble_col_wr(0 as uint32_t, 1 as uint32_t, iv & 0xffff as uint32_t);
    fm1_ble_col_wr(
        0 as uint32_t,
        15 as uint32_t,
        iv >> 16 as ::core::ffi::c_int,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.filtercntl as *mut uint16_t,
        (::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.filtercntl as *const uint16_t,
        ) as ::core::ffi::c_int
            & !(8 as ::core::ffi::c_uint) as uint16_t as ::core::ffi::c_int) as uint16_t
            as uint16_t,
    );
    drv.scan_active = (if (*s).active as ::core::ffi::c_int != 0 {
        1 as ::core::ffi::c_uint
    } else {
        0 as ::core::ffi::c_uint
    }) as uint8_t;
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.format as *mut uint16_t,
        (if drv.scan_active as ::core::ffi::c_int != 0 {
            0 as ::core::ffi::c_uint
        } else {
            0x100 as ::core::ffi::c_uint
        }) as uint16_t,
    );
    fm1_ble_col_wr(
        0 as uint32_t,
        6 as uint32_t,
        0x2100 as uint32_t | 37 as uint32_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxptr[0 as ::core::ffi::c_int as usize] as *mut uint16_t,
        ((&raw mut (*(&raw mut bb_storage.0.block.rx as *mut C2RustUnnamed_6)
            .offset(0 as ::core::ffi::c_int as isize))
        .buf as *mut uint8_t)
            .offset(20 as ::core::ffi::c_uint as isize) as uintptr_t)
            .wrapping_sub(&raw mut bb_storage.0.block as uintptr_t) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxptr[1 as ::core::ffi::c_int as usize] as *mut uint16_t,
        ((&raw mut (*(&raw mut bb_storage.0.block.rx as *mut C2RustUnnamed_6)
            .offset(1 as ::core::ffi::c_int as isize))
        .buf as *mut uint8_t)
            .offset(20 as ::core::ffi::c_uint as isize) as uintptr_t)
            .wrapping_sub(&raw mut bb_storage.0.block as uintptr_t) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxbufcntl[0 as ::core::ffi::c_int as usize] as *mut uint8_t,
        (::core::ptr::read_volatile::<uint8_t>(
            &raw const bb_storage.0.block.cb.rxbufcntl[0 as ::core::ffi::c_int as usize]
                as *const uint8_t,
        ) as ::core::ffi::c_int
            & !(1 as ::core::ffi::c_uint) as uint8_t as ::core::ffi::c_int) as uint8_t
            as uint8_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxbufcntl[1 as ::core::ffi::c_int as usize] as *mut uint8_t,
        (::core::ptr::read_volatile::<uint8_t>(
            &raw const bb_storage.0.block.cb.rxbufcntl[1 as ::core::ffi::c_int as usize]
                as *const uint8_t,
        ) as ::core::ffi::c_int
            & !(1 as ::core::ffi::c_uint) as uint8_t as ::core::ffi::c_int) as uint8_t
            as uint8_t,
    );
    hw_rx_wipe(0 as uint32_t);
    hw_rx_wipe(1 as uint32_t);
    b = 0 as uint32_t;
    while b < 2 as uint32_t {
        let mut p: *mut uint8_t = (&raw mut (*(&raw mut bb_storage.0.block.tx
            as *mut C2RustUnnamed_5)
            .offset(b as isize))
        .buf as *mut uint8_t)
            .offset(20 as ::core::ffi::c_uint as isize);
        i = 0 as uint32_t;
        while i < 6 as uint32_t {
            *p.offset(i as isize) = *(*s).own.offset(i as isize);
            *p.offset((6 as uint32_t).wrapping_add(i) as isize) = 0 as uint8_t;
            i = i.wrapping_add(1);
        }
        ::core::ptr::write_volatile(
            &raw mut bb_storage.0.block.cb.txahdr[b as usize] as *mut uint16_t,
            (3 as uint32_t
                | (((*s).own_rand as ::core::ffi::c_uint & 1 as ::core::ffi::c_uint) as uint32_t)
                    << 4 as ::core::ffi::c_int) as uint16_t,
        );
        ::core::ptr::write_volatile(
            &raw mut bb_storage.0.block.cb.txdhdr[b as usize] as *mut uint16_t,
            ((12 as ::core::ffi::c_uint) << 8 as ::core::ffi::c_int) as uint16_t,
        );
        b = b.wrapping_add(1);
    }
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txtog as *mut uint16_t,
        0 as uint16_t,
    );
    fm1_csync();
    fm1_ble_col_wr(0 as uint32_t, 2 as uint32_t, 0x1000 as uint32_t);
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl as *mut uint16_t,
        (::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.optcntl as *const uint16_t,
        ) as ::core::ffi::c_int
            & !(0x200 as ::core::ffi::c_uint) as uint16_t as ::core::ffi::c_int) as uint16_t
            as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl as *mut uint16_t,
        (::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.optcntl as *const uint16_t,
        ) as ::core::ffi::c_uint
            | 0xc00 as ::core::ffi::c_uint) as uint16_t as uint16_t,
    );
    hw_scan_backoff_reset();
    drv.scan_ch = 37 as uint8_t;
    drv.scan_evts = 0 as uint32_t;
    fm1_csync();
    fm1_ble_link_irqs_on(0 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 7 as uint32_t, 0 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 0 as uint32_t, 0 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 14 as uint32_t, 0 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 0 as uint32_t, 0 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 14 as uint32_t, 0x8000 as uint32_t);
    drv.state = HW_SCAN as ::core::ffi::c_int as uint8_t;
    drv.r#gen = drv.r#gen.wrapping_add(1);
}
unsafe extern "C" fn ble_hw_scan_stop() {
    hw_stop(
        BDS_SCAN as ::core::ffi::c_int as uint8_t,
        (60 as ::core::ffi::c_uint as uint32_t)
            .wrapping_mul(625 as uint32_t)
            .wrapping_add(2500 as uint32_t),
    );
    drv.state = HW_OFF as ::core::ffi::c_int as uint8_t;
    drv.r#gen = drv.r#gen.wrapping_add(1);
}
unsafe extern "C" fn hw_scan_backoff(mut type_0: uint8_t) {
    let mut r: uint8_t = 0;
    if drv.scan_active == 0 {
        return;
    }
    if type_0 as ::core::ffi::c_uint == 0x4 as ::core::ffi::c_uint {
        if drv.bo_sent != 0 {
            drv.bo_sent = 0 as uint8_t;
            drv.bo_fail = 0 as uint8_t;
            drv.bo_succ = drv.bo_succ.wrapping_add(1);
            if drv.bo_succ as ::core::ffi::c_uint >= 2 as ::core::ffi::c_uint {
                drv.bo_succ = 0 as uint8_t;
                drv.bo_upper = (if drv.bo_upper as ::core::ffi::c_uint > 1 as ::core::ffi::c_uint {
                    (drv.bo_upper as ::core::ffi::c_uint).wrapping_div(2 as ::core::ffi::c_uint)
                } else {
                    1 as ::core::ffi::c_uint
                }) as uint16_t;
            }
        }
        return;
    }
    if type_0 as ::core::ffi::c_uint != 0 as ::core::ffi::c_uint
        && type_0 as ::core::ffi::c_uint != 0x6 as ::core::ffi::c_uint
    {
        return;
    }
    drv.bo_count = drv.bo_count.wrapping_sub(1);
    if drv.bo_count as ::core::ffi::c_int == 0 as ::core::ffi::c_int {
        if drv.bo_sent != 0 {
            drv.bo_succ = 0 as uint8_t;
            drv.bo_fail = drv.bo_fail.wrapping_add(1);
            if drv.bo_fail as ::core::ffi::c_uint >= 2 as ::core::ffi::c_uint {
                drv.bo_fail = 0 as uint8_t;
                drv.bo_upper =
                    (if (drv.bo_upper as ::core::ffi::c_uint) < 256 as ::core::ffi::c_uint {
                        (drv.bo_upper as ::core::ffi::c_uint).wrapping_mul(2 as ::core::ffi::c_uint)
                    } else {
                        256 as ::core::ffi::c_uint
                    }) as uint16_t;
            }
        }
        drv.bo_sent = 1 as uint8_t;
        ble_hw_rand(&raw mut r, 1 as uint8_t);
        drv.bo_count = (1 as ::core::ffi::c_uint).wrapping_add(
            (r as ::core::ffi::c_int % drv.bo_upper as ::core::ffi::c_int) as ::core::ffi::c_uint,
        ) as uint8_t;
        if drv.bo_count == 0 {
            drv.bo_count = 1 as uint8_t;
        }
    }
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.format as *mut uint16_t,
        (::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.format) as ::core::ffi::c_uint
            & !(0x100 as ::core::ffi::c_uint)
            | (if drv.bo_count as ::core::ffi::c_uint == 1 as ::core::ffi::c_uint {
                0 as ::core::ffi::c_uint
            } else {
                0x100 as ::core::ffi::c_uint
            })) as uint16_t,
    );
}
unsafe extern "C" fn hw_scan_take(mut b: uint32_t) {
    let mut ah: uint16_t =
        ::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxahdr[b as usize]);
    let mut dh: uint16_t =
        ::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxdhdr[b as usize]);
    let mut st: uint16_t =
        ::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxstat[b as usize]);
    let mut rssi: uint16_t = ::core::ptr::read_volatile(
        &raw const bb_storage.0.block.cb.rssi[2 as ::core::ffi::c_int as usize],
    );
    let mut n: uint8_t = (dh as ::core::ffi::c_int >> 8 as ::core::ffi::c_int) as uint8_t;
    let mut type_0: uint8_t = (ah as ::core::ffi::c_uint & 0xf as ::core::ffi::c_uint) as uint8_t;
    let mut ch: uint8_t =
        ::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.lastchmap) as uint8_t;
    let mut pdu: *mut uint8_t = ::core::ptr::null_mut::<uint8_t>();
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxstat[b as usize] as *mut uint16_t,
        0 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxdhdr[b as usize] as *mut uint16_t,
        ::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.rxstat[b as usize] as *const uint16_t,
        ),
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxahdr[b as usize] as *mut uint16_t,
        ::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.rxdhdr[b as usize] as *const uint16_t,
        ),
    );
    if st as ::core::ffi::c_uint & 0xf as ::core::ffi::c_uint != 1 as ::core::ffi::c_uint {
        return;
    }
    if (n as ::core::ffi::c_uint) < 6 as ::core::ffi::c_uint
        || n as ::core::ffi::c_uint > 37 as ::core::ffi::c_uint
    {
        return;
    }
    if type_0 as ::core::ffi::c_uint == 0x3 as ::core::ffi::c_uint
        || type_0 as ::core::ffi::c_uint == 0x5 as ::core::ffi::c_uint
    {
        return;
    }
    pdu = (&raw mut (*(&raw mut bb_storage.0.block.rx as *mut C2RustUnnamed_6).offset(b as isize))
        .buf as *mut uint8_t)
        .offset((20 as ::core::ffi::c_uint).wrapping_sub(2 as ::core::ffi::c_uint) as isize)
        as *mut uint8_t;
    *pdu.offset(0 as ::core::ffi::c_int as isize) = ah as uint8_t;
    *pdu.offset(1 as ::core::ffi::c_int as isize) = n;
    hw_scan_backoff(type_0);
    ble_ll_hw_adv_report(
        pdu,
        (n as ::core::ffi::c_uint).wrapping_add(2 as ::core::ffi::c_uint) as uint8_t,
        rssi,
        ch,
    );
}
unsafe extern "C" fn hw_rx_scan() {
    let mut t1: uint32_t = 0;
    let mut t2: uint32_t = 0;
    let mut k: uint32_t = 0;
    let mut took: uint32_t = 0 as uint32_t;
    let mut tries: uint32_t = 0 as uint32_t;
    let mut c0: uint8_t = 0;
    let mut c1: uint8_t = 0;
    loop {
        t1 = (::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxtog)
            as ::core::ffi::c_uint
            & 1 as ::core::ffi::c_uint) as uint32_t;
        c0 = ::core::ptr::read_volatile(
            &raw const bb_storage.0.block.cb.rxbufcntl[0 as ::core::ffi::c_int as usize],
        );
        c1 = ::core::ptr::read_volatile(
            &raw const bb_storage.0.block.cb.rxbufcntl[1 as ::core::ffi::c_int as usize],
        );
        t2 = (::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxtog)
            as ::core::ffi::c_uint
            & 1 as ::core::ffi::c_uint) as uint32_t;
        if !(t1 != t2 && {
            tries = tries.wrapping_add(1);
            tries < 4 as uint32_t
        }) {
            break;
        }
    }
    k = 0 as uint32_t;
    while k < 2 as uint32_t {
        let mut b: uint32_t = t2 ^ k;
        if (if b != 0 {
            c1 as ::core::ffi::c_int
        } else {
            c0 as ::core::ffi::c_int
        }) as ::core::ffi::c_uint
            & 1 as ::core::ffi::c_uint
            != 0
        {
            hw_scan_take(b);
            ::core::ptr::write_volatile(
                &raw mut bb_storage.0.block.cb.rxbufcntl[b as usize] as *mut uint8_t,
                (::core::ptr::read_volatile::<uint8_t>(
                    &raw const bb_storage.0.block.cb.rxbufcntl[b as usize] as *const uint8_t,
                ) as ::core::ffi::c_int
                    & !(1 as ::core::ffi::c_uint) as uint8_t as ::core::ffi::c_int)
                    as uint8_t as uint8_t,
            );
            took = took.wrapping_add(1);
        }
        k = k.wrapping_add(1);
    }
    if took == 0
        && (::core::ptr::read_volatile(
            &raw const bb_storage.0.block.cb.rxdhdr[(t2 ^ 1 as uint32_t) as usize],
        ) as ::core::ffi::c_int
            != 0
            || ::core::ptr::read_volatile(
                &raw const bb_storage.0.block.cb.rxstat[(t2 ^ 1 as uint32_t) as usize],
            ) as ::core::ffi::c_int
                != 0)
    {
        hw_scan_take(t2 ^ 1 as uint32_t);
        took = took.wrapping_add(1);
    }
    took == 0;
}
unsafe extern "C" fn hw_scan_event() {
    fm1_ble_col_wr(
        0 as uint32_t,
        6 as uint32_t,
        0x2100 as uint32_t | drv.scan_ch as uint32_t,
    );
    drv.scan_ch = (if drv.scan_ch as ::core::ffi::c_uint >= 39 as ::core::ffi::c_uint {
        37 as ::core::ffi::c_uint
    } else {
        (drv.scan_ch as ::core::ffi::c_uint).wrapping_add(1 as ::core::ffi::c_uint)
    }) as uint8_t;
    drv.scan_evts = drv.scan_evts.wrapping_add(1);
    cb_rfprio(
        (if drv.scan_evts.wrapping_rem(6 as uint32_t) != 0 {
            17 as ::core::ffi::c_uint
        } else {
            26 as ::core::ffi::c_uint
        }) as uint16_t,
    );
}
unsafe extern "C" fn hw_adr(mut r: *mut uint16_t, mut a: *const uint8_t) {
    ::core::ptr::write_volatile(
        r.offset(0 as ::core::ffi::c_int as isize),
        (*a.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
            | (*a.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_int)
                << 8 as ::core::ffi::c_int) as uint16_t,
    );
    ::core::ptr::write_volatile(
        r.offset(1 as ::core::ffi::c_int as isize),
        (*a.offset(2 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
            | (*a.offset(3 as ::core::ffi::c_int as isize) as ::core::ffi::c_int)
                << 8 as ::core::ffi::c_int) as uint16_t,
    );
    ::core::ptr::write_volatile(
        r.offset(2 as ::core::ffi::c_int as isize),
        (*a.offset(4 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
            | (*a.offset(5 as ::core::ffi::c_int as isize) as ::core::ffi::c_int)
                << 8 as ::core::ffi::c_int) as uint16_t,
    );
}
unsafe extern "C" fn ble_hw_init_start(mut in_0: *const ble_hw_init) {
    let mut p: *const uint8_t = (*in_0).cind;
    let mut iv: uint32_t = (*in_0).interval as uint32_t;
    let mut win: uint32_t = (*in_0).window as uint32_t;
    let mut b: uint32_t = 0;
    let mut i: uint32_t = 0;
    hw_cpy(
        &raw mut drv.init_own as *mut uint8_t,
        p.offset(2 as ::core::ffi::c_int as isize),
        6 as uint32_t,
    );
    hw_cpy(
        &raw mut drv.init_peer as *mut uint8_t,
        p.offset(8 as ::core::ffi::c_int as isize),
        6 as uint32_t,
    );
    drv.init_own_rand = ((*p.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
        >> 6 as ::core::ffi::c_int) as ::core::ffi::c_uint
        & 1 as ::core::ffi::c_uint) as uint8_t;
    drv.init_peer_rand = ((*p.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
        >> 7 as ::core::ffi::c_int) as ::core::ffi::c_uint
        & 1 as ::core::ffi::c_uint) as uint8_t;
    drv.ic = (*in_0).conn;
    hw_link_open();
    cb_rfprio(26 as uint16_t);
    fm1_ble_col_wr(0 as uint32_t, 8 as uint32_t, 0 as uint32_t);
    if win.wrapping_add(4 as uint32_t) > iv {
        if iv > 4 as uint32_t {
            win = iv.wrapping_sub(4 as uint32_t);
        } else {
            iv = 5 as ::core::ffi::c_uint as uint32_t;
            win = 1 as ::core::ffi::c_uint as uint32_t;
        }
    }
    cb_window(win.wrapping_mul(625 as uint32_t));
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.wincntl2 as *mut uint16_t,
        50 as uint16_t,
    );
    fm1_ble_col_wr(0 as uint32_t, 1 as uint32_t, iv & 0xffff as uint32_t);
    fm1_ble_col_wr(
        0 as uint32_t,
        15 as uint32_t,
        iv >> 16 as ::core::ffi::c_int,
    );
    fm1_ble_col_wr(
        0 as uint32_t,
        6 as uint32_t,
        0x2100 as uint32_t | 37 as uint32_t,
    );
    hw_adr(
        &raw mut bb_storage.0.block.cb.localadr as *mut uint16_t,
        &raw mut drv.init_own as *mut uint8_t as *const uint8_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.format as *mut uint16_t,
        0x8 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl as *mut uint16_t,
        (::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.optcntl as *const uint16_t,
        ) as ::core::ffi::c_int
            & !(0x10 as ::core::ffi::c_uint) as uint16_t as ::core::ffi::c_int) as uint16_t
            as uint16_t,
    );
    hw_adr(
        &raw mut bb_storage.0.block.cb.whitelist as *mut uint16_t,
        &raw mut drv.init_peer as *mut uint8_t as *const uint8_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.filtercntl as *mut uint16_t,
        (::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.filtercntl) as uint32_t
            & 0x7e as uint32_t
            | 1 as uint32_t
            | (drv.init_peer_rand as uint32_t) << 8 as ::core::ffi::c_int) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.filtercntl as *mut uint16_t,
        (::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.filtercntl as *const uint16_t,
        ) as ::core::ffi::c_uint
            | 0x10 as ::core::ffi::c_uint) as uint16_t as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl as *mut uint16_t,
        (::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.optcntl as *const uint16_t,
        ) as ::core::ffi::c_int
            & !(0x8 as ::core::ffi::c_uint) as uint16_t as ::core::ffi::c_int) as uint16_t
            as uint16_t,
    );
    hw_adr(
        &raw mut bb_storage.0.block.cb.targetadr as *mut uint16_t,
        &raw mut drv.init_peer as *mut uint8_t as *const uint8_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxptr[0 as ::core::ffi::c_int as usize] as *mut uint16_t,
        ((&raw mut (*(&raw mut bb_storage.0.block.rx as *mut C2RustUnnamed_6)
            .offset(0 as ::core::ffi::c_int as isize))
        .buf as *mut uint8_t)
            .offset(20 as ::core::ffi::c_uint as isize) as uintptr_t)
            .wrapping_sub(&raw mut bb_storage.0.block as uintptr_t) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxptr[1 as ::core::ffi::c_int as usize] as *mut uint16_t,
        ((&raw mut (*(&raw mut bb_storage.0.block.rx as *mut C2RustUnnamed_6)
            .offset(1 as ::core::ffi::c_int as isize))
        .buf as *mut uint8_t)
            .offset(20 as ::core::ffi::c_uint as isize) as uintptr_t)
            .wrapping_sub(&raw mut bb_storage.0.block as uintptr_t) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxbufcntl[0 as ::core::ffi::c_int as usize] as *mut uint8_t,
        (::core::ptr::read_volatile::<uint8_t>(
            &raw const bb_storage.0.block.cb.rxbufcntl[0 as ::core::ffi::c_int as usize]
                as *const uint8_t,
        ) as ::core::ffi::c_int
            & !(1 as ::core::ffi::c_uint) as uint8_t as ::core::ffi::c_int) as uint8_t
            as uint8_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxbufcntl[1 as ::core::ffi::c_int as usize] as *mut uint8_t,
        (::core::ptr::read_volatile::<uint8_t>(
            &raw const bb_storage.0.block.cb.rxbufcntl[1 as ::core::ffi::c_int as usize]
                as *const uint8_t,
        ) as ::core::ffi::c_int
            & !(1 as ::core::ffi::c_uint) as uint8_t as ::core::ffi::c_int) as uint8_t
            as uint8_t,
    );
    hw_rx_wipe(0 as uint32_t);
    hw_rx_wipe(1 as uint32_t);
    b = 0 as uint32_t;
    while b < 2 as uint32_t {
        let mut q: *mut uint8_t = (&raw mut (*(&raw mut bb_storage.0.block.tx
            as *mut C2RustUnnamed_5)
            .offset(b as isize))
        .buf as *mut uint8_t)
            .offset(20 as ::core::ffi::c_uint as isize);
        i = 0 as uint32_t;
        while i < 34 as uint32_t {
            *q.offset(i as isize) = *p.offset((2 as uint32_t).wrapping_add(i) as isize);
            i = i.wrapping_add(1);
        }
        ::core::ptr::write_volatile(
            &raw mut bb_storage.0.block.cb.txahdr[b as usize] as *mut uint16_t,
            (5 as uint32_t
                | (drv.init_own_rand as uint32_t) << 4 as ::core::ffi::c_int
                | (drv.init_peer_rand as uint32_t) << 5 as ::core::ffi::c_int)
                as uint16_t,
        );
        ::core::ptr::write_volatile(
            &raw mut bb_storage.0.block.cb.txdhdr[b as usize] as *mut uint16_t,
            ((34 as ::core::ffi::c_uint) << 8 as ::core::ffi::c_int) as uint16_t,
        );
        b = b.wrapping_add(1);
    }
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txtog as *mut uint16_t,
        0 as uint16_t,
    );
    fm1_csync();
    fm1_ble_col_wr(0 as uint32_t, 2 as uint32_t, 0x3000 as uint32_t);
    drv.scan_ch = 37 as uint8_t;
    drv.scan_evts = 0 as uint32_t;
    drv.init_hit = 0 as uint8_t;
    drv.master = 0 as uint8_t;
    fm1_csync();
    fm1_ble_link_irqs_on(0 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 7 as uint32_t, 0 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 0 as uint32_t, 0 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 14 as uint32_t, 0 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 0 as uint32_t, 0 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 14 as uint32_t, 0x8000 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 9 as uint32_t, 1 as uint32_t);
    drv.state = HW_INIT as ::core::ffi::c_int as uint8_t;
    drv.r#gen = drv.r#gen.wrapping_add(1);
    drv.init_t0 = fm1_ticks();
}
unsafe extern "C" fn ble_hw_init_stop() {
    hw_stop(
        BDS_INIT as ::core::ffi::c_int as uint8_t,
        (60 as ::core::ffi::c_uint as uint32_t)
            .wrapping_mul(625 as uint32_t)
            .wrapping_add(2500 as uint32_t),
    );
    drv.state = HW_OFF as ::core::ffi::c_int as uint8_t;
    drv.r#gen = drv.r#gen.wrapping_add(1);
}
unsafe extern "C" fn hw_init_stale(mut n: uint32_t) -> ::core::ffi::c_int {
    return (fm1_ticks()
        .wrapping_sub(drv.init_t0)
        .wrapping_div(24 as uint32_t)
        < (10 as uint32_t).wrapping_add(n).wrapping_mul(8 as uint32_t))
        as ::core::ffi::c_int;
}
unsafe extern "C" fn hw_init_take(mut b: uint32_t) {
    let mut ah: uint16_t =
        ::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxahdr[b as usize]);
    let mut dh: uint16_t =
        ::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxdhdr[b as usize]);
    let mut st: uint16_t =
        ::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxstat[b as usize]);
    let mut p: *const uint8_t = (&raw mut (*(&raw mut bb_storage.0.block.rx
        as *mut C2RustUnnamed_6)
        .offset(b as isize))
    .buf as *mut uint8_t)
        .offset(20 as ::core::ffi::c_uint as isize);
    let mut n: uint8_t = (dh as ::core::ffi::c_int >> 8 as ::core::ffi::c_int) as uint8_t;
    let mut type_0: uint8_t = (ah as ::core::ffi::c_uint & 0xf as ::core::ffi::c_uint) as uint8_t;
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxstat[b as usize] as *mut uint16_t,
        0 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxdhdr[b as usize] as *mut uint16_t,
        ::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.rxstat[b as usize] as *const uint16_t,
        ),
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxahdr[b as usize] as *mut uint16_t,
        ::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.rxdhdr[b as usize] as *const uint16_t,
        ),
    );
    if st as ::core::ffi::c_uint & 0xf as ::core::ffi::c_uint != 1 as ::core::ffi::c_uint
        || (n as ::core::ffi::c_uint) < 6 as ::core::ffi::c_uint
        || n as ::core::ffi::c_uint > 37 as ::core::ffi::c_uint
    {
        return;
    }
    if hw_init_stale(n as uint32_t) != 0 {
        return;
    }
    if (type_0 as ::core::ffi::c_uint == 0 as ::core::ffi::c_uint
        || type_0 as ::core::ffi::c_uint == 0x1 as ::core::ffi::c_uint
            && n as ::core::ffi::c_uint == 12 as ::core::ffi::c_uint
            && ble_eq(
                p.offset(6 as ::core::ffi::c_int as isize),
                &raw mut drv.init_own as *mut uint8_t,
                6 as uint32_t,
            ) != 0
            && ((ah as ::core::ffi::c_int >> 7 as ::core::ffi::c_int) as ::core::ffi::c_uint
                & 1 as ::core::ffi::c_uint) as uint8_t as ::core::ffi::c_int
                == drv.init_own_rand as ::core::ffi::c_int)
        && ble_eq(p, &raw mut drv.init_peer as *mut uint8_t, 6 as uint32_t) != 0
        && ((ah as ::core::ffi::c_int >> 6 as ::core::ffi::c_int) as ::core::ffi::c_uint
            & 1 as ::core::ffi::c_uint) as uint8_t as ::core::ffi::c_int
            == drv.init_peer_rand as ::core::ffi::c_int
    {
        if drv.init_hit == 0 {
            drv.init_hit = 1 as uint8_t;
            drv.init_t_hit = fm1_ticks();
        }
    }
}
unsafe extern "C" fn hw_rx_init() {
    let mut t: uint32_t = ::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxtog)
        as uint32_t
        & 1 as uint32_t;
    let mut k: uint32_t = 0;
    let mut took: uint32_t = 0 as uint32_t;
    k = 0 as uint32_t;
    while k < 2 as uint32_t {
        if ::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxbufcntl[k as usize])
            as ::core::ffi::c_uint
            & 1 as ::core::ffi::c_uint
            != 0
        {
            hw_init_take(k);
            ::core::ptr::write_volatile(
                &raw mut bb_storage.0.block.cb.rxbufcntl[k as usize] as *mut uint8_t,
                (::core::ptr::read_volatile::<uint8_t>(
                    &raw const bb_storage.0.block.cb.rxbufcntl[k as usize] as *const uint8_t,
                ) as ::core::ffi::c_int
                    & !(1 as ::core::ffi::c_uint) as uint8_t as ::core::ffi::c_int)
                    as uint8_t as uint8_t,
            );
            took = took.wrapping_add(1);
        }
        k = k.wrapping_add(1);
    }
    if took == 0
        && (::core::ptr::read_volatile(
            &raw const bb_storage.0.block.cb.rxdhdr[(t ^ 1 as uint32_t) as usize],
        ) as ::core::ffi::c_int
            != 0
            || ::core::ptr::read_volatile(
                &raw const bb_storage.0.block.cb.rxstat[(t ^ 1 as uint32_t) as usize],
            ) as ::core::ffi::c_int
                != 0)
    {
        hw_init_take(t ^ 1 as uint32_t);
    }
}
unsafe extern "C" fn hw_first_anchor(mut c: *const ble_hw_conn) -> uint32_t {
    let mut n: uint32_t = (2 as uint32_t)
        .wrapping_mul((*c).win_offset as uint32_t)
        .wrapping_add(4 as uint32_t);
    let mut late: uint32_t = fm1_ticks()
        .wrapping_sub(drv.init_t_hit)
        .wrapping_div(24 as uint32_t);
    let mut adj: uint32_t = 0 as uint32_t;
    if late > 625 as uint32_t {
        adj = late
            .wrapping_sub(500 as uint32_t)
            .wrapping_add(624 as uint32_t)
            .wrapping_div(625 as uint32_t);
    }
    if adj.wrapping_add(3 as uint32_t) > n {
        adj = n.wrapping_sub(3 as uint32_t);
    }
    return n.wrapping_sub(adj).wrapping_sub(1 as uint32_t);
}
unsafe extern "C" fn hw_master_setup() {
    let mut c: *const ble_hw_conn = &raw mut drv.ic;
    let mut a: uint32_t = 0;
    let mut k: uint32_t = 0;
    cb_rfprio(28 as uint16_t);
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.anchor as *mut uint16_t,
        0x8000 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txtog as *mut uint16_t,
        (::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.txtog as *const uint16_t,
        ) as ::core::ffi::c_int
            & !(2 as ::core::ffi::c_uint) as uint16_t as ::core::ffi::c_int) as uint16_t
            as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxtog as *mut uint16_t,
        0 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.bdaddr[0 as ::core::ffi::c_int as usize] as *mut uint16_t,
        (*c).aa as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.bdaddr[1 as ::core::ffi::c_int as usize] as *mut uint16_t,
        ((*c).aa >> 16 as ::core::ffi::c_int) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.crcword[0 as ::core::ffi::c_int as usize] as *mut uint16_t,
        (*c).crc_init as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.crcword[1 as ::core::ffi::c_int as usize] as *mut uint16_t,
        ((*c).crc_init >> 16 as ::core::ffi::c_int & 0xff as uint32_t) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl as *mut uint16_t,
        (::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.optcntl as *const uint16_t,
        ) as ::core::ffi::c_uint
            | 4 as ::core::ffi::c_uint) as uint16_t as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl as *mut uint16_t,
        (::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.optcntl as *const uint16_t,
        ) as ::core::ffi::c_int
            & !(0x200 as ::core::ffi::c_uint) as uint16_t as ::core::ffi::c_int) as uint16_t
            as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl as *mut uint16_t,
        (::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.optcntl as *const uint16_t,
        ) as ::core::ffi::c_uint
            | 0xc00 as ::core::ffi::c_uint) as uint16_t as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl as *mut uint16_t,
        (::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.optcntl as *const uint16_t,
        ) as ::core::ffi::c_uint
            | 0x1000 as ::core::ffi::c_uint) as uint16_t as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.intframe as *mut uint16_t,
        (::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.intframe)
            as ::core::ffi::c_uint
            & !(0x30 as ::core::ffi::c_uint)
            | 0x10 as ::core::ffi::c_uint) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txbufcntl[0 as ::core::ffi::c_int as usize] as *mut uint8_t,
        (::core::ptr::read_volatile::<uint8_t>(
            &raw const bb_storage.0.block.cb.txbufcntl[0 as ::core::ffi::c_int as usize]
                as *const uint8_t,
        ) as ::core::ffi::c_uint
            | 1 as ::core::ffi::c_uint) as uint8_t as uint8_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txbufcntl[1 as ::core::ffi::c_int as usize] as *mut uint8_t,
        (::core::ptr::read_volatile::<uint8_t>(
            &raw const bb_storage.0.block.cb.txbufcntl[1 as ::core::ffi::c_int as usize]
                as *const uint8_t,
        ) as ::core::ffi::c_uint
            | 1 as ::core::ffi::c_uint) as uint8_t as uint8_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.anchor as *mut uint16_t,
        (::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.anchor) as ::core::ffi::c_uint
            & 0x8000 as ::core::ffi::c_uint
            | 4 as ::core::ffi::c_uint) as uint16_t,
    );
    fm1_ble_col_wr(0 as uint32_t, 5 as uint32_t, 0 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 4 as uint32_t, 0 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 7 as uint32_t, 0 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 0 as uint32_t, 0 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 14 as uint32_t, 0 as uint32_t);
    a = hw_first_anchor(c);
    k = 0 as uint32_t;
    while k < 2 as uint32_t {
        fm1_ble_col_wr(0 as uint32_t, 0 as uint32_t, a & 0xffff as uint32_t);
        fm1_ble_col_wr(
            0 as uint32_t,
            14 as uint32_t,
            0x8000 as uint32_t | a >> 16 as ::core::ffi::c_int,
        );
        k = k.wrapping_add(1);
    }
    fm1_ble_col_wr(0 as uint32_t, 2 as uint32_t, 0x6000 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 8 as uint32_t, 0 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 3 as uint32_t, 0 as uint32_t);
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.evtcount as *mut uint16_t,
        0 as uint16_t,
    );
    cb_window(
        ((*c).win_size as uint32_t)
            .wrapping_mul(1250 as uint32_t)
            .wrapping_add(1250 as uint32_t),
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.wincntl2 as *mut uint16_t,
        50 as uint16_t,
    );
    fm1_ble_col_wr(
        0 as uint32_t,
        1 as uint32_t,
        (2 as uint32_t).wrapping_mul((*c).interval as uint32_t),
    );
    fm1_ble_col_wr(
        0 as uint32_t,
        15 as uint32_t,
        0x8000 as uint32_t
            | (2 as uint32_t).wrapping_mul((*c).interval as uint32_t) >> 16 as ::core::ffi::c_int,
    );
    cb_channels(&raw const (*c).chm as *const uint8_t);
    fm1_ble_col_wr(
        0 as uint32_t,
        6 as uint32_t,
        0x8000 as uint32_t
            | ((*c).hop as uint32_t) << 8 as ::core::ffi::c_int
            | (*c).hop as uint32_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txahdr[1 as ::core::ffi::c_int as usize] as *mut uint16_t,
        0 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txahdr[0 as ::core::ffi::c_int as usize] as *mut uint16_t,
        ::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.txahdr[1 as ::core::ffi::c_int as usize]
                as *const uint16_t,
        ),
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txdhdr[(::core::ptr::read_volatile(
            &raw const bb_storage.0.block.cb.txtog,
        ) as ::core::ffi::c_uint
            & 1 as ::core::ffi::c_uint) as usize] as *mut uint16_t,
        1 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txdhdr[(::core::ptr::read_volatile(
            &raw const bb_storage.0.block.cb.txtog,
        ) as ::core::ffi::c_uint
            & 1 as ::core::ffi::c_uint
            ^ 1 as ::core::ffi::c_uint) as usize] as *mut uint16_t,
        5 as uint16_t,
    );
    fm1_csync();
    drv.state = HW_CONN as ::core::ffi::c_int as uint8_t;
    drv.master = 1 as uint8_t;
    drv.r#gen = drv.r#gen.wrapping_add(1);
    drv.rx_next = 0 as uint8_t;
    drv.rx_sn = 0 as uint8_t;
    drv.rx_any = 0 as uint8_t;
    drv.rx_seen = drv.rx_any;
    drv.tx_rec[1 as ::core::ffi::c_int as usize] = 0 as uint8_t;
    drv.tx_rec[0 as ::core::ffi::c_int as usize] = drv.tx_rec[1 as ::core::ffi::c_int as usize];
    drv.tx_md[1 as ::core::ffi::c_int as usize] = 0 as uint8_t;
    drv.tx_md[0 as ::core::ffi::c_int as usize] = drv.tx_md[1 as ::core::ffi::c_int as usize];
    drv.upd = 0 as uint8_t;
    drv.win_wide = 1 as uint8_t;
    drv.wide_from = 0 as uint16_t;
    drv.interval = (*c).interval;
    drv.sca = (*c).sca;
    drv.last_evt = 0xffff as uint16_t;
    ble_hw_stat.connects = ble_hw_stat.connects.wrapping_add(1);
    hwd.conn_t0 = fm1_ticks();
    hwd.c3_seen = 0 as uint8_t;
    hwd.first_rx = hwd.c3_seen;
    ble_ll_hw_master_start();
}
unsafe extern "C" fn hw_init_event() {
    if drv.init_hit != 0 {
        hw_master_setup();
        return;
    }
    fm1_ble_col_wr(
        0 as uint32_t,
        6 as uint32_t,
        0x2100 as uint32_t | drv.scan_ch as uint32_t,
    );
    drv.scan_ch = (if drv.scan_ch as ::core::ffi::c_uint >= 39 as ::core::ffi::c_uint {
        37 as ::core::ffi::c_uint
    } else {
        (drv.scan_ch as ::core::ffi::c_uint).wrapping_add(1 as ::core::ffi::c_uint)
    }) as uint8_t;
    drv.scan_evts = drv.scan_evts.wrapping_add(1);
    cb_rfprio(
        (if drv.scan_evts.wrapping_rem(6 as uint32_t) != 0 {
            26 as ::core::ffi::c_uint
        } else {
            30 as ::core::ffi::c_uint
        }) as uint16_t,
    );
}
unsafe extern "C" fn ble_hw_conn_start(mut c: *const ble_hw_conn) {
    let mut h0: uint16_t = 0;
    cb_rfprio(28 as uint16_t);
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.anchor as *mut uint16_t,
        0x8000 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txtog as *mut uint16_t,
        (::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.txtog as *const uint16_t,
        ) as ::core::ffi::c_int
            & !(2 as ::core::ffi::c_uint) as uint16_t as ::core::ffi::c_int) as uint16_t
            as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxtog as *mut uint16_t,
        0 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.bdaddr[0 as ::core::ffi::c_int as usize] as *mut uint16_t,
        (*c).aa as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.bdaddr[1 as ::core::ffi::c_int as usize] as *mut uint16_t,
        ((*c).aa >> 16 as ::core::ffi::c_int) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.crcword[0 as ::core::ffi::c_int as usize] as *mut uint16_t,
        (*c).crc_init as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.crcword[1 as ::core::ffi::c_int as usize] as *mut uint16_t,
        ((*c).crc_init >> 16 as ::core::ffi::c_int & 0xff as uint32_t) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl as *mut uint16_t,
        (::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.optcntl as *const uint16_t,
        ) as ::core::ffi::c_uint
            | 4 as ::core::ffi::c_uint) as uint16_t as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl as *mut uint16_t,
        (::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.optcntl as *const uint16_t,
        ) as ::core::ffi::c_int
            & !(0x200 as ::core::ffi::c_uint) as uint16_t as ::core::ffi::c_int) as uint16_t
            as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl as *mut uint16_t,
        (::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.optcntl as *const uint16_t,
        ) as ::core::ffi::c_uint
            | 0xc00 as ::core::ffi::c_uint) as uint16_t as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.optcntl as *mut uint16_t,
        (::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.optcntl as *const uint16_t,
        ) as ::core::ffi::c_uint
            | 0x1000 as ::core::ffi::c_uint) as uint16_t as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.intframe as *mut uint16_t,
        (::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.intframe)
            as ::core::ffi::c_uint
            & !(0x30 as ::core::ffi::c_uint)
            | 0x10 as ::core::ffi::c_uint) as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txbufcntl[0 as ::core::ffi::c_int as usize] as *mut uint8_t,
        (::core::ptr::read_volatile::<uint8_t>(
            &raw const bb_storage.0.block.cb.txbufcntl[0 as ::core::ffi::c_int as usize]
                as *const uint8_t,
        ) as ::core::ffi::c_uint
            | 1 as ::core::ffi::c_uint) as uint8_t as uint8_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txbufcntl[1 as ::core::ffi::c_int as usize] as *mut uint8_t,
        (::core::ptr::read_volatile::<uint8_t>(
            &raw const bb_storage.0.block.cb.txbufcntl[1 as ::core::ffi::c_int as usize]
                as *const uint8_t,
        ) as ::core::ffi::c_uint
            | 1 as ::core::ffi::c_uint) as uint8_t as uint8_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.anchor as *mut uint16_t,
        (::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.anchor) as ::core::ffi::c_uint
            & 0x8000 as ::core::ffi::c_uint
            | 4 as ::core::ffi::c_uint) as uint16_t,
    );
    fm1_ble_col_wr(0 as uint32_t, 5 as uint32_t, 0 as uint32_t);
    fm1_ble_col_wr(
        0 as uint32_t,
        4 as uint32_t,
        if (*c).win_offset as ::core::ffi::c_int != 0 {
            0x8000 as uint32_t
                | (2 as uint32_t)
                    .wrapping_mul((*c).win_offset as uint32_t)
                    .wrapping_sub(1 as uint32_t)
        } else {
            0 as uint32_t
        },
    );
    fm1_ble_col_wr(
        0 as uint32_t,
        2 as uint32_t,
        (7 as uint32_t) << 12 as ::core::ffi::c_int,
    );
    drv.widening = hw_widening((*c).interval, (*c).sca) as uint16_t;
    cb_widen(drv.widening as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 8 as uint32_t, 0 as uint32_t);
    fm1_ble_col_wr(0 as uint32_t, 3 as uint32_t, 0 as uint32_t);
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.evtcount as *mut uint16_t,
        0 as uint16_t,
    );
    cb_window(
        ((*c).win_size as uint32_t)
            .wrapping_mul(1250 as uint32_t)
            .wrapping_add(1250 as uint32_t),
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.wincntl2 as *mut uint16_t,
        50 as uint16_t,
    );
    fm1_ble_col_wr(
        0 as uint32_t,
        1 as uint32_t,
        (2 as uint32_t).wrapping_mul((*c).interval as uint32_t),
    );
    fm1_ble_col_wr(
        0 as uint32_t,
        15 as uint32_t,
        0x8000 as uint32_t
            | (2 as uint32_t).wrapping_mul((*c).interval as uint32_t) >> 16 as ::core::ffi::c_int,
    );
    cb_channels(&raw const (*c).chm as *const uint8_t);
    fm1_ble_col_wr(
        0 as uint32_t,
        6 as uint32_t,
        0x8000 as uint32_t
            | ((*c).hop as uint32_t) << 8 as ::core::ffi::c_int
            | (*c).hop as uint32_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txahdr[1 as ::core::ffi::c_int as usize] as *mut uint16_t,
        0 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txahdr[0 as ::core::ffi::c_int as usize] as *mut uint16_t,
        ::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.txahdr[1 as ::core::ffi::c_int as usize]
                as *const uint16_t,
        ),
    );
    h0 = ((::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.txtog)
        as ::core::ffi::c_uint
        & 1 as ::core::ffi::c_uint)
        << 2 as ::core::ffi::c_int
        | 1 as ::core::ffi::c_uint) as uint16_t;
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txdhdr[0 as ::core::ffi::c_int as usize] as *mut uint16_t,
        h0,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txdhdr[1 as ::core::ffi::c_int as usize] as *mut uint16_t,
        (h0 as ::core::ffi::c_uint ^ 4 as ::core::ffi::c_uint) as uint16_t,
    );
    fm1_csync();
    drv.state = HW_CONN as ::core::ffi::c_int as uint8_t;
    drv.master = 0 as uint8_t;
    drv.r#gen = drv.r#gen.wrapping_add(1);
    drv.rx_next = 0 as uint8_t;
    drv.rx_sn = 0 as uint8_t;
    drv.rx_any = 0 as uint8_t;
    drv.rx_seen = drv.rx_any;
    drv.tx_rec[1 as ::core::ffi::c_int as usize] = 0 as uint8_t;
    drv.tx_rec[0 as ::core::ffi::c_int as usize] = drv.tx_rec[1 as ::core::ffi::c_int as usize];
    drv.tx_md[1 as ::core::ffi::c_int as usize] = 0 as uint8_t;
    drv.tx_md[0 as ::core::ffi::c_int as usize] = drv.tx_md[1 as ::core::ffi::c_int as usize];
    drv.upd = 0 as uint8_t;
    drv.win_wide = 1 as uint8_t;
    drv.wide_from = 0 as uint16_t;
    drv.interval = (*c).interval;
    drv.sca = (*c).sca;
    drv.last_evt = 0xffff as uint16_t;
    ble_hw_stat.connects = ble_hw_stat.connects.wrapping_add(1);
    hwd.conn_t0 = fm1_ticks();
    hwd.c3_seen = 0 as uint8_t;
    hwd.first_rx = hwd.c3_seen;
}
unsafe extern "C" fn ble_hw_conn_stop() {
    ble_hw_adv_stop();
}
unsafe extern "C" fn ble_hw_conn_update(mut u: *const ble_hw_conn_upd) {
    drv.u = *u;
    drv.upd_instant = (*u).instant;
    drv.upd = (drv.upd as ::core::ffi::c_int | UPD_CONN as ::core::ffi::c_int) as uint8_t;
    fm1_ble_col_wr(0 as uint32_t, 5 as uint32_t, (*u).instant as uint32_t);
    cb_rfprio(30 as uint16_t);
}
unsafe extern "C" fn ble_hw_chmap_update(mut chm: *const uint8_t, mut instant: uint16_t) {
    hw_cpy(
        &raw mut drv.chm as *mut uint8_t,
        chm as *const uint8_t,
        5 as uint32_t,
    );
    drv.chm_instant = instant;
    drv.upd = (drv.upd as ::core::ffi::c_int | UPD_CHM as ::core::ffi::c_int) as uint8_t;
    fm1_ble_col_wr(0 as uint32_t, 5 as uint32_t, instant as uint32_t);
    cb_rfprio(30 as uint16_t);
}
unsafe extern "C" fn ble_hw_set_lengths(mut max_tx: uint8_t, mut max_rx: uint8_t) {}
unsafe extern "C" fn ble_hw_tx_kick() {}
unsafe extern "C" fn hw_tx_read() -> uint32_t {
    return ::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.txtog) as uint32_t
        & 1 as uint32_t
        | (::core::ptr::read_volatile(
            &raw const bb_storage.0.block.cb.txbufcntl[0 as ::core::ffi::c_int as usize],
        ) as uint32_t
            & 1 as uint32_t)
            << 1 as ::core::ffi::c_int
        | (::core::ptr::read_volatile(
            &raw const bb_storage.0.block.cb.txbufcntl[1 as ::core::ffi::c_int as usize],
        ) as uint32_t
            & 1 as uint32_t)
            << 2 as ::core::ffi::c_int;
}
unsafe extern "C" fn hw_tx_empty(mut b: uint32_t, mut s: uint32_t) -> ::core::ffi::c_int {
    let mut g: uint8_t = drv.r#gen;
    let mut md: uint8_t = 0;
    let mut pdu: *mut uint8_t = ::core::ptr::null_mut::<uint8_t>();
    let mut n: uint16_t = 0;
    if drv.tx_rec[b as usize] != 0 {
        drv.tx_rec[b as usize] = 0 as uint8_t;
        ble_hw_stat.acked = ble_hw_stat.acked.wrapping_add(1);
        ble_ll_hw_tx_acked();
        if drv.r#gen as ::core::ffi::c_int != g as ::core::ffi::c_int
            || drv.state as ::core::ffi::c_int != HW_CONN as ::core::ffi::c_int
        {
            return 0 as ::core::ffi::c_int;
        }
    }
    pdu = (&raw mut (*(&raw mut bb_storage.0.block.tx as *mut C2RustUnnamed_5).offset(b as isize))
        .buf as *mut uint8_t)
        .offset((20 as ::core::ffi::c_uint).wrapping_sub(2 as ::core::ffi::c_uint) as isize)
        as *mut uint8_t;
    n = ble_ll_hw_tx(pdu);
    if n == 0 {
        ::core::ptr::write_volatile(
            &raw mut bb_storage.0.block.cb.intframe as *mut uint16_t,
            (::core::ptr::read_volatile::<uint16_t>(
                &raw const bb_storage.0.block.cb.intframe as *const uint16_t,
            ) as ::core::ffi::c_int
                & !(0x40 as ::core::ffi::c_uint) as uint16_t as ::core::ffi::c_int)
                as uint16_t as uint16_t,
        );
        return 1 as ::core::ffi::c_int;
    }
    md = ((*pdu.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
        >> 4 as ::core::ffi::c_int) as ::core::ffi::c_uint
        & 1 as ::core::ffi::c_uint) as uint8_t;
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txahdr[b as usize] as *mut uint16_t,
        0 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txdhdr[b as usize] as *mut uint16_t,
        (::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.txdhdr[b as usize])
            as uint32_t
            & 4 as uint32_t
            | (*pdu.offset(1 as ::core::ffi::c_int as isize) as uint32_t)
                << 8 as ::core::ffi::c_int
            | (md as uint32_t) << 3 as ::core::ffi::c_int
            | *pdu.offset(0 as ::core::ffi::c_int as isize) as uint32_t & 3 as uint32_t)
            as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.intframe as *mut uint16_t,
        (::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.intframe) as uint32_t
            & !(0x40 as uint32_t)
            | (md as uint32_t) << 6 as ::core::ffi::c_int) as uint16_t,
    );
    fm1_ble_compiler_barrier();
    fm1_csync();
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.txbufcntl[b as usize] as *mut uint8_t,
        (::core::ptr::read_volatile::<uint8_t>(
            &raw const bb_storage.0.block.cb.txbufcntl[b as usize] as *const uint8_t,
        ) as ::core::ffi::c_int
            & !(1 as ::core::ffi::c_uint) as uint8_t as ::core::ffi::c_int) as uint8_t
            as uint8_t,
    );
    drv.tx_rec[b as usize] = 1 as uint8_t;
    drv.tx_md[b as usize] = md;
    drv.tx_at[b as usize] = drv.last_evt;
    ble_hw_stat.tx = ble_hw_stat.tx.wrapping_add(1);
    return 1 as ::core::ffi::c_int;
}
unsafe extern "C" fn hw_tx_held(mut b: uint32_t) {
    if drv.tx_rec[b as usize] == 0 {
        return;
    }
    if drv.tx_md[b as usize] == 0 && ble_ll_hw_tx_pending() != 0 {
        drv.tx_md[b as usize] = 1 as uint8_t;
        ::core::ptr::write_volatile(
            &raw mut bb_storage.0.block.cb.txdhdr[b as usize] as *mut uint16_t,
            (::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.txdhdr[b as usize])
                as ::core::ffi::c_uint
                | 8 as ::core::ffi::c_uint) as uint16_t,
        );
    }
}
unsafe extern "C" fn hw_tx_service() {
    let mut s1: uint32_t = 0;
    let mut s2: uint32_t = 0;
    let mut s: uint32_t = 0;
    let mut t: uint32_t = 0;
    let mut k: uint32_t = 0;
    if drv.state as ::core::ffi::c_int != HW_CONN as ::core::ffi::c_int {
        return;
    }
    s1 = hw_tx_read();
    s2 = hw_tx_read();
    s = if (s1 ^ s2) & 1 as uint32_t != 0 {
        s2
    } else {
        s1
    };
    t = s & 1 as uint32_t;
    k = 0 as uint32_t;
    while k < 2 as uint32_t {
        let mut b: uint32_t = t ^ k;
        if s >> (1 as uint32_t).wrapping_add(b) & 1 as uint32_t != 0 {
            if hw_tx_empty(b, s) == 0 {
                return;
            }
        } else {
            hw_tx_held(b);
        }
        k = k.wrapping_add(1);
    }
}
unsafe extern "C" fn hw_any(mut p: *const uint8_t, mut n: uint32_t) -> ::core::ffi::c_int {
    loop {
        let fresh83 = n;
        n = n.wrapping_sub(1);
        if !(fresh83 != 0) {
            break;
        }
        let fresh84 = p;
        p = p.offset(1);
        if *fresh84 != 0 {
            return 1 as ::core::ffi::c_int;
        }
    }
    return 0 as ::core::ffi::c_int;
}
unsafe extern "C" fn hw_adv_parse(mut b: uint32_t, mut o: *mut hw_adv_pdu) -> ::core::ffi::c_int {
    let mut p: *mut uint8_t = (&raw mut (*(&raw mut bb_storage.0.block.rx as *mut C2RustUnnamed_6)
        .offset(b as isize))
    .buf as *mut uint8_t)
        .offset(20 as ::core::ffi::c_uint as isize);
    let mut adva: *const uint8_t = drv.adv.adv.offset(2 as ::core::ffi::c_int as isize);
    let mut t: uint8_t =
        (::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxahdr[b as usize])
            as ::core::ffi::c_uint
            & 0xf as ::core::ffi::c_uint) as uint8_t;
    let mut n: uint8_t =
        (::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxdhdr[b as usize])
            as ::core::ffi::c_int
            >> 8 as ::core::ffi::c_int) as uint8_t;
    if hw_any(p, 6 as uint32_t) != 0
        && ble_eq(
            p.offset(6 as ::core::ffi::c_int as isize),
            adva,
            6 as uint32_t,
        ) != 0
    {
        (*o).pdu = p.offset(-(2 as ::core::ffi::c_int as isize));
        (*o).layout = 1 as uint8_t;
        if t as ::core::ffi::c_uint != 3 as ::core::ffi::c_uint
            && t as ::core::ffi::c_uint != 5 as ::core::ffi::c_uint
        {
            t = (if n as ::core::ffi::c_uint == 12 as ::core::ffi::c_uint {
                3 as ::core::ffi::c_uint
            } else if n as ::core::ffi::c_uint == 34 as ::core::ffi::c_uint {
                5 as ::core::ffi::c_uint
            } else if hw_any(p.offset(12 as ::core::ffi::c_int as isize), 22 as uint32_t) != 0 {
                5 as ::core::ffi::c_uint
            } else {
                3 as ::core::ffi::c_uint
            }) as uint8_t;
            *(*o).pdu.offset(0 as ::core::ffi::c_int as isize) = (t as ::core::ffi::c_uint
                | 0x40 as ::core::ffi::c_uint
                | ((*drv.adv.adv.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_int
                    >> 6 as ::core::ffi::c_int) as ::core::ffi::c_uint
                    & 1 as ::core::ffi::c_uint)
                    << 7 as ::core::ffi::c_int)
                as uint8_t;
        } else {
            *(*o).pdu.offset(0 as ::core::ffi::c_int as isize) =
                ::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxahdr[b as usize])
                    as uint8_t;
        }
        (*o).type_0 = t;
        (*o).len = (if t as ::core::ffi::c_uint == 3 as ::core::ffi::c_uint {
            12 as ::core::ffi::c_uint
        } else {
            34 as ::core::ffi::c_uint
        }) as uint8_t;
        *(*o).pdu.offset(1 as ::core::ffi::c_int as isize) = (*o).len;
        return 1 as ::core::ffi::c_int;
    }
    t = (*p.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
        & 0xf as ::core::ffi::c_uint) as uint8_t;
    if (t as ::core::ffi::c_uint == 3 as ::core::ffi::c_uint
        && *p.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
            == 12 as ::core::ffi::c_uint
        || t as ::core::ffi::c_uint == 5 as ::core::ffi::c_uint
            && *p.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
                == 34 as ::core::ffi::c_uint)
        && hw_any(p.offset(2 as ::core::ffi::c_int as isize), 6 as uint32_t) != 0
        && ble_eq(
            p.offset(8 as ::core::ffi::c_int as isize),
            adva,
            6 as uint32_t,
        ) != 0
    {
        (*o).pdu = p;
        (*o).layout = 2 as uint8_t;
        (*o).type_0 = t;
        (*o).len = *p.offset(1 as ::core::ffi::c_int as isize);
        return 1 as ::core::ffi::c_int;
    }
    return 0 as ::core::ffi::c_int;
}
unsafe extern "C" fn hw_adv_find(mut found: *mut uint8_t) -> ::core::ffi::c_int {
    let mut o: hw_adv_pdu = hw_adv_pdu {
        pdu: ::core::ptr::null_mut::<uint8_t>(),
        type_0: 0,
        len: 0,
        layout: 0,
    };
    let mut n: uint32_t = drv.rx_next as uint32_t & 1 as uint32_t;
    let mut prev: uint32_t = ::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxtog)
        as uint32_t
        & 1 as uint32_t
        ^ 1 as uint32_t;
    if hw_adv_parse(prev, &raw mut o) != 0 {
        *found = BDF_TOG_PREV as ::core::ffi::c_int as uint8_t;
        return prev as ::core::ffi::c_int;
    }
    if ::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxbufcntl[n as usize])
        as ::core::ffi::c_uint
        & 1 as ::core::ffi::c_uint
        != 0
    {
        *found = BDF_CNTL as ::core::ffi::c_int as uint8_t;
        return n as ::core::ffi::c_int;
    }
    if ::core::ptr::read_volatile(
        &raw const bb_storage.0.block.cb.rxbufcntl[(n ^ 1 as uint32_t) as usize],
    ) as ::core::ffi::c_uint
        & 1 as ::core::ffi::c_uint
        != 0
    {
        *found = BDF_CNTL_OTHER as ::core::ffi::c_int as uint8_t;
        return (n ^ 1 as uint32_t) as ::core::ffi::c_int;
    }
    if hw_adv_parse(prev ^ 1 as uint32_t, &raw mut o) != 0 {
        *found = BDF_TOG_CUR as ::core::ffi::c_int as uint8_t;
        return (prev ^ 1 as uint32_t) as ::core::ffi::c_int;
    }
    *found = BDF_NONE as ::core::ffi::c_int as uint8_t;
    return -(1 as ::core::ffi::c_int);
}
unsafe extern "C" fn hw_rx_adv(mut b: uint32_t, mut found: uint8_t) {
    let mut o: hw_adv_pdu = hw_adv_pdu {
        pdu: ::core::ptr::null_mut::<uint8_t>(),
        type_0: 0,
        len: 0,
        layout: 0,
    };
    let mut ah: uint16_t =
        ::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxahdr[b as usize]);
    let mut st: uint16_t =
        ::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxstat[b as usize]);
    let mut s: uint8_t = (st as ::core::ffi::c_uint & 0xf as ::core::ffi::c_uint) as uint8_t;
    let mut ok: ::core::ffi::c_int = hw_adv_parse(b, &raw mut o);
    match found as ::core::ffi::c_int {
        1 | 2 | 3 | _ => {}
    }
    if !(ok != 0 && o.layout as ::core::ffi::c_uint == 2 as ::core::ffi::c_uint) {
        ok != 0;
    }
    ok != 0
        && o.layout as ::core::ffi::c_uint == 1 as ::core::ffi::c_uint
        && ah as ::core::ffi::c_uint & 0xf as ::core::ffi::c_uint != 3 as ::core::ffi::c_uint
        && ah as ::core::ffi::c_uint & 0xf as ::core::ffi::c_uint != 5 as ::core::ffi::c_uint;
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxbufcntl[b as usize] as *mut uint8_t,
        (::core::ptr::read_volatile::<uint8_t>(
            &raw const bb_storage.0.block.cb.rxbufcntl[b as usize] as *const uint8_t,
        ) as ::core::ffi::c_int
            & !(1 as ::core::ffi::c_uint) as uint8_t as ::core::ffi::c_int) as uint8_t
            as uint8_t,
    );
    drv.rx_next = (b ^ 1 as uint32_t) as uint8_t;
    if !(ok != 0 && s as ::core::ffi::c_uint == 0 as ::core::ffi::c_uint) {
        ok != 0 && s as ::core::ffi::c_uint != 1 as ::core::ffi::c_uint;
    }
    if ok == 0
        || s as ::core::ffi::c_uint != 0 as ::core::ffi::c_uint
            && s as ::core::ffi::c_uint != 1 as ::core::ffi::c_uint
        || o.type_0 as ::core::ffi::c_uint != 0x5 as ::core::ffi::c_uint
    {
        ok != 0
            && o.type_0 as ::core::ffi::c_uint == 0x3 as ::core::ffi::c_uint
            && (s as ::core::ffi::c_uint == 0 as ::core::ffi::c_uint
                || s as ::core::ffi::c_uint == 1 as ::core::ffi::c_uint);
        hw_rx_wipe(b);
        return;
    }
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxstat[b as usize] as *mut uint16_t,
        0 as uint16_t,
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxdhdr[b as usize] as *mut uint16_t,
        ::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.rxstat[b as usize] as *const uint16_t,
        ),
    );
    ::core::ptr::write_volatile(
        &raw mut bb_storage.0.block.cb.rxahdr[b as usize] as *mut uint16_t,
        ::core::ptr::read_volatile::<uint16_t>(
            &raw const bb_storage.0.block.cb.rxdhdr[b as usize] as *const uint16_t,
        ),
    );
    if ble_ll_hw_connect_ind(
        o.pdu,
        (o.len as ::core::ffi::c_uint).wrapping_add(2 as ::core::ffi::c_uint) as uint8_t,
    ) == 0
        && drv.state as ::core::ffi::c_int == HW_ADV as ::core::ffi::c_int
    {
        hw_adv_program();
    }
}
unsafe extern "C" fn hw_rx_adv_isr(mut t0: uint32_t) {
    let mut g: uint8_t = drv.r#gen;
    let mut f: uint8_t = 0;
    let mut k: uint32_t = 0;
    let mut w: uint32_t = 0 as uint32_t;
    let mut b: ::core::ffi::c_int = hw_adv_find(&raw mut f);
    ::core::ptr::read_volatile(
        &raw const bb_storage.0.block.cb.rxbufcntl
            [(drv.rx_next as ::core::ffi::c_uint & 1 as ::core::ffi::c_uint) as usize],
    ) as ::core::ffi::c_uint
        & 1 as ::core::ffi::c_uint
        == 0;
    while b < 0 as ::core::ffi::c_int && {
        w = fm1_ticks().wrapping_sub(t0).wrapping_div(24 as uint32_t);
        w < 600 as uint32_t
    } {
        b = hw_adv_find(&raw mut f);
    }
    if b < 0 as ::core::ffi::c_int {
        return;
    }
    while f as ::core::ffi::c_int >= BDF_TOG_PREV as ::core::ffi::c_int
        && ::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxbufcntl[b as usize])
            as ::core::ffi::c_uint
            & 1 as ::core::ffi::c_uint
            == 0
        && fm1_ticks().wrapping_sub(t0).wrapping_div(24 as uint32_t) < 400 as uint32_t
    {}
    if w != 0 {
        let mut o: hw_adv_pdu = hw_adv_pdu {
            pdu: ::core::ptr::null_mut::<uint8_t>(),
            type_0: 0,
            len: 0,
            layout: 0,
        };
        if hw_adv_parse(b as uint32_t, &raw mut o) != 0 {
        } else {
        };
    }
    k = 0 as uint32_t;
    while k < 2 as uint32_t
        && b >= 0 as ::core::ffi::c_int
        && drv.state as ::core::ffi::c_int == HW_ADV as ::core::ffi::c_int
        && drv.r#gen as ::core::ffi::c_int == g as ::core::ffi::c_int
    {
        hw_rx_adv(b as uint32_t, f);
        if drv.r#gen as ::core::ffi::c_int != g as ::core::ffi::c_int
            || drv.state as ::core::ffi::c_int != HW_ADV as ::core::ffi::c_int
        {
            return;
        }
        b = hw_adv_find(&raw mut f);
        k = k.wrapping_add(1);
    }
}
unsafe extern "C" fn hw_rx_adv_late() {
    let mut o: hw_adv_pdu = hw_adv_pdu {
        pdu: ::core::ptr::null_mut::<uint8_t>(),
        type_0: 0,
        len: 0,
        layout: 0,
    };
    let mut g: uint8_t = drv.r#gen;
    let mut f: uint8_t = 0;
    let mut k: uint32_t = 0;
    let mut b: ::core::ffi::c_int = hw_adv_find(&raw mut f);
    if b < 0 as ::core::ffi::c_int {
        return;
    }
    if hw_adv_parse(b as uint32_t, &raw mut o) != 0 {
    } else {
    };
    k = 0 as uint32_t;
    while k < 2 as uint32_t
        && b >= 0 as ::core::ffi::c_int
        && drv.state as ::core::ffi::c_int == HW_ADV as ::core::ffi::c_int
        && drv.r#gen as ::core::ffi::c_int == g as ::core::ffi::c_int
    {
        hw_rx_adv(b as uint32_t, f);
        if drv.r#gen as ::core::ffi::c_int != g as ::core::ffi::c_int
            || drv.state as ::core::ffi::c_int != HW_ADV as ::core::ffi::c_int
        {
            return;
        }
        b = hw_adv_find(&raw mut f);
        k = k.wrapping_add(1);
    }
}
unsafe extern "C" fn hw_rx_service() {
    let mut g: uint8_t = drv.r#gen;
    if drv.state as ::core::ffi::c_int == HW_ADV as ::core::ffi::c_int {
        fm1_ble_compiler_barrier();
        hw_rx_adv_late();
        return;
    }
    while drv.state as ::core::ffi::c_int == HW_CONN as ::core::ffi::c_int
        && ::core::ptr::read_volatile(
            &raw const bb_storage.0.block.cb.rxbufcntl[drv.rx_next as usize],
        ) as ::core::ffi::c_uint
            & 1 as ::core::ffi::c_uint
            != 0
    {
        let mut b: uint32_t = drv.rx_next as uint32_t;
        let mut dh: uint16_t = 0;
        let mut st: uint16_t = 0;
        fm1_ble_compiler_barrier();
        dh = ::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxdhdr[b as usize]);
        st = ::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxstat[b as usize]);
        ::core::ptr::read_volatile(&raw const bb_storage.0.block.cb.rxtog) as uint32_t
            & 1 as uint32_t
            != b;
        drv.rx_next = (drv.rx_next as ::core::ffi::c_uint ^ 1 as ::core::ffi::c_uint) as uint8_t;
        if st as ::core::ffi::c_uint & 0xf as ::core::ffi::c_uint == 1 as ::core::ffi::c_uint {
            drv.rx_any = 1 as uint8_t;
            drv.rx_seen = drv.rx_any;
        }
        if hwd.first_rx == 0 {
            hwd.first_rx = 1 as uint8_t;
        }
        if st as ::core::ffi::c_uint & 0xf as ::core::ffi::c_uint != 1 as ::core::ffi::c_uint {
            ble_hw_stat.rx_error = ble_hw_stat.rx_error.wrapping_add(1);
        } else if (dh as ::core::ffi::c_int >> 3 as ::core::ffi::c_int) as ::core::ffi::c_uint
            & 1 as ::core::ffi::c_uint
            != drv.rx_sn as ::core::ffi::c_uint
        {
            ble_hw_stat.rx_repeat = ble_hw_stat.rx_repeat.wrapping_add(1);
        } else {
            let mut pdu: *mut uint8_t = (&raw mut (*(&raw mut bb_storage.0.block.rx
                as *mut C2RustUnnamed_6)
                .offset(b as isize))
            .buf as *mut uint8_t)
                .offset((20 as ::core::ffi::c_uint).wrapping_sub(2 as ::core::ffi::c_uint) as isize)
                as *mut uint8_t;
            drv.rx_sn = (drv.rx_sn as ::core::ffi::c_uint ^ 1 as ::core::ffi::c_uint) as uint8_t;
            ble_hw_stat.rx = ble_hw_stat.rx.wrapping_add(1);
            dh as ::core::ffi::c_int >> 8 as ::core::ffi::c_int == 0
                && dh as ::core::ffi::c_uint & 3 as ::core::ffi::c_uint == 1 as ::core::ffi::c_uint;
            *pdu.offset(0 as ::core::ffi::c_int as isize) =
                (dh as ::core::ffi::c_uint & 0x1f as ::core::ffi::c_uint) as uint8_t;
            *pdu.offset(1 as ::core::ffi::c_int as isize) =
                (dh as ::core::ffi::c_int >> 8 as ::core::ffi::c_int) as uint8_t;
            if *pdu.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_int != 0
                || *pdu.offset(0 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint
                    & 3 as ::core::ffi::c_uint
                    != 1 as ::core::ffi::c_uint
            {
                ble_ll_hw_rx(
                    pdu,
                    (*pdu.offset(1 as ::core::ffi::c_int as isize) as ::core::ffi::c_uint)
                        .wrapping_add(2 as ::core::ffi::c_uint) as uint16_t,
                );
            }
            if drv.r#gen as ::core::ffi::c_int != g as ::core::ffi::c_int {
                return;
            }
        }
        ::core::ptr::write_volatile(
            &raw mut bb_storage.0.block.cb.rxbufcntl[b as usize] as *mut uint8_t,
            (::core::ptr::read_volatile::<uint8_t>(
                &raw const bb_storage.0.block.cb.rxbufcntl[b as usize] as *const uint8_t,
            ) as ::core::ffi::c_int
                & !(1 as ::core::ffi::c_uint) as uint8_t as ::core::ffi::c_int)
                as uint8_t as uint8_t,
        );
    }
}
unsafe extern "C" fn hw_instants(mut counter: uint16_t) {
    if drv.upd as ::core::ffi::c_int & UPD_CHM as ::core::ffi::c_int != 0
        && (drv.chm_instant as ::core::ffi::c_int - counter as ::core::ffi::c_int) as int16_t
            as ::core::ffi::c_int
            <= 1 as ::core::ffi::c_int
    {
        if ((drv.chm_instant as ::core::ffi::c_int - counter as ::core::ffi::c_int) as int16_t
            as ::core::ffi::c_int)
            < 1 as ::core::ffi::c_int
        {
            ble_hw_stat.late_instant = ble_hw_stat.late_instant.wrapping_add(1);
        }
        cb_channels(&raw mut drv.chm as *mut uint8_t as *const uint8_t);
        drv.upd = (drv.upd as ::core::ffi::c_int
            & !(UPD_CHM as ::core::ffi::c_int) as uint8_t as ::core::ffi::c_int)
            as uint8_t;
    }
    if drv.upd as ::core::ffi::c_int & UPD_CONN as ::core::ffi::c_int != 0
        && (drv.upd_instant as ::core::ffi::c_int - counter as ::core::ffi::c_int) as int16_t
            as ::core::ffi::c_int
            <= 1 as ::core::ffi::c_int
    {
        let mut u: *const ble_hw_conn_upd = &raw mut drv.u;
        let mut w: uint32_t = 0;
        if ((drv.upd_instant as ::core::ffi::c_int - counter as ::core::ffi::c_int) as int16_t
            as ::core::ffi::c_int)
            < 1 as ::core::ffi::c_int
        {
            ble_hw_stat.late_instant = ble_hw_stat.late_instant.wrapping_add(1);
        }
        if drv.master != 0 {
            fm1_ble_col_wr(
                0 as uint32_t,
                4 as uint32_t,
                if (*u).win_offset as ::core::ffi::c_int != 0 {
                    0x8000 as uint32_t | (2 as uint32_t).wrapping_mul((*u).win_offset as uint32_t)
                } else {
                    0 as uint32_t
                },
            );
            cb_window(
                ((*u).win_size as uint32_t)
                    .wrapping_mul(1250 as uint32_t)
                    .wrapping_add(625 as uint32_t),
            );
            ::core::ptr::write_volatile(
                &raw mut bb_storage.0.block.cb.wincntl2 as *mut uint16_t,
                50 as uint16_t,
            );
            fm1_ble_col_wr(0 as uint32_t, 2 as uint32_t, 0x6000 as uint32_t);
            fm1_ble_col_wr(
                0 as uint32_t,
                1 as uint32_t,
                (2 as uint32_t).wrapping_mul((*u).interval as uint32_t),
            );
            fm1_ble_col_wr(
                0 as uint32_t,
                15 as uint32_t,
                0x8000 as uint32_t
                    | (2 as uint32_t).wrapping_mul((*u).interval as uint32_t)
                        >> 16 as ::core::ffi::c_int,
            );
            drv.interval = (*u).interval;
            drv.win_wide = 1 as uint8_t;
            drv.wide_from = (drv.upd_instant as ::core::ffi::c_uint)
                .wrapping_add(2 as ::core::ffi::c_uint) as uint16_t;
            drv.upd = (drv.upd as ::core::ffi::c_int
                & !(UPD_CONN as ::core::ffi::c_int) as uint8_t as ::core::ffi::c_int)
                as uint8_t;
            return;
        }
        w = hw_widening((*u).interval, drv.sca);
        cb_window(
            ((*u).win_size as uint32_t)
                .wrapping_mul(1250 as uint32_t)
                .wrapping_add(625 as uint32_t)
                .wrapping_add(w),
        );
        ::core::ptr::write_volatile(
            &raw mut bb_storage.0.block.cb.wincntl2 as *mut uint16_t,
            50 as uint16_t,
        );
        fm1_ble_col_wr(
            0 as uint32_t,
            2 as uint32_t,
            (7 as uint32_t) << 12 as ::core::ffi::c_int,
        );
        cb_widen(w);
        drv.widening = w as uint16_t;
        fm1_ble_col_wr(
            0 as uint32_t,
            4 as uint32_t,
            if (*u).win_offset as ::core::ffi::c_int != 0 {
                0x8000 as uint32_t
                    | (2 as uint32_t)
                        .wrapping_mul((*u).win_offset as uint32_t)
                        .wrapping_sub(1 as uint32_t)
            } else {
                0 as uint32_t
            },
        );
        fm1_ble_col_wr(
            0 as uint32_t,
            1 as uint32_t,
            (2 as uint32_t).wrapping_mul((*u).interval as uint32_t),
        );
        fm1_ble_col_wr(
            0 as uint32_t,
            15 as uint32_t,
            0x8000 as uint32_t
                | (2 as uint32_t).wrapping_mul((*u).interval as uint32_t)
                    >> 16 as ::core::ffi::c_int,
        );
        drv.interval = (*u).interval;
        drv.win_wide = 1 as uint8_t;
        drv.wide_from = drv.upd_instant;
        drv.upd = (drv.upd as ::core::ffi::c_int
            & !(UPD_CONN as ::core::ffi::c_int) as uint8_t as ::core::ffi::c_int)
            as uint8_t;
    }
}
unsafe extern "C" fn hw_event_service() {
    let mut c3: uint16_t = 0;
    let mut counter: uint16_t = 0;
    let mut rx_ok: uint8_t = 0;
    if drv.state as ::core::ffi::c_int != HW_CONN as ::core::ffi::c_int {
        return;
    }
    c3 = fm1_ble_col_rd(0 as uint32_t, 3 as uint32_t) as uint16_t;
    if c3 == 0 {
        if hwd.c3_seen == 0 {
            hwd.c3_seen = 1 as uint8_t;
        }
        return;
    }
    counter = (c3 as ::core::ffi::c_uint).wrapping_sub(1 as ::core::ffi::c_uint) as uint16_t;
    if counter as ::core::ffi::c_int == drv.last_evt as ::core::ffi::c_int {
        return;
    }
    drv.last_evt as ::core::ffi::c_uint == 0xffff as ::core::ffi::c_uint;
    drv.last_evt = counter;
    ble_hw_stat.events = ble_hw_stat.events.wrapping_add(1);
    rx_ok = drv.rx_seen;
    drv.rx_seen = 0 as uint8_t;
    hw_instants(counter);
    if drv.master != 0 {
        if drv.win_wide as ::core::ffi::c_int != 0
            && rx_ok as ::core::ffi::c_int != 0
            && (counter as ::core::ffi::c_int - drv.wide_from as ::core::ffi::c_int) as int16_t
                as ::core::ffi::c_int
                >= 0 as ::core::ffi::c_int
            && drv.upd == 0
        {
            cb_window(0 as uint32_t);
            ::core::ptr::write_volatile(
                &raw mut bb_storage.0.block.cb.wincntl2 as *mut uint16_t,
                30 as uint16_t,
            );
            fm1_ble_col_wr(0 as uint32_t, 4 as uint32_t, 0 as uint32_t);
            cb_rfprio(28 as uint16_t);
            drv.win_wide = 0 as uint8_t;
        }
        ble_ll_hw_event_end(counter, rx_ok);
        return;
    }
    if drv.win_wide as ::core::ffi::c_int != 0
        && rx_ok as ::core::ffi::c_int != 0
        && (counter as ::core::ffi::c_int - drv.wide_from as ::core::ffi::c_int) as int16_t
            as ::core::ffi::c_int
            >= 0 as ::core::ffi::c_int
        && drv.upd == 0
    {
        cb_window(
            (2 as uint32_t)
                .wrapping_mul(drv.widening as uint32_t)
                .wrapping_add(50 as uint32_t),
        );
        fm1_ble_col_wr(0 as uint32_t, 4 as uint32_t, 0 as uint32_t);
        cb_rfprio(28 as uint16_t);
        drv.win_wide = 0 as uint8_t;
    }
    ble_ll_hw_event_end(counter, rx_ok);
}
unsafe extern "C" fn hw_isr_end(mut t0: uint32_t) {
    let mut d: uint32_t = fm1_ticks().wrapping_sub(t0);
    if d > ble_hw_stat.isr_max_ticks {
        ble_hw_stat.isr_max_ticks = d;
    }
}
#[cfg_attr(fm1, unsafe(no_mangle))]
pub unsafe extern "C" fn ble_wl82_rx_irq() {
    let mut t0: uint32_t = fm1_ticks();
    let mut conn: uint8_t = (drv.state as ::core::ffi::c_int == HW_CONN as ::core::ffi::c_int)
        as ::core::ffi::c_int as uint8_t;
    hwd.isr_t0 = t0;
    ::core::ptr::write_volatile(
        &raw mut fm1_ble_bc.irqs as *mut uint32_t,
        ::core::ptr::read_volatile::<uint32_t>(&raw const fm1_ble_bc.irqs as *const uint32_t)
            .wrapping_add(1),
    );
    fm1_ble_rx_ack(0 as uint32_t);
    if drv.state as ::core::ffi::c_int == HW_SCAN as ::core::ffi::c_int {
        fm1_ble_compiler_barrier();
        hw_rx_scan();
        hw_isr_end(t0);
        return;
    }
    if drv.state as ::core::ffi::c_int == HW_INIT as ::core::ffi::c_int {
        fm1_ble_compiler_barrier();
        hw_rx_init();
        hw_isr_end(t0);
        return;
    }
    if drv.state as ::core::ffi::c_int == HW_ADV as ::core::ffi::c_int {
        fm1_ble_compiler_barrier();
        hw_rx_adv_isr(t0);
        hw_isr_end(t0);
        return;
    }
    if drv.state as ::core::ffi::c_int != HW_OFF as ::core::ffi::c_int
        && ::core::ptr::read_volatile(
            &raw const bb_storage.0.block.cb.rxbufcntl[drv.rx_next as usize],
        ) as ::core::ffi::c_uint
            & 1 as ::core::ffi::c_uint
            == 0
    {
        ::core::ptr::read_volatile(
            &raw const bb_storage.0.block.cb.rxbufcntl
                [(drv.rx_next as ::core::ffi::c_uint ^ 1 as ::core::ffi::c_uint) as usize],
        ) as ::core::ffi::c_uint
            & 1 as ::core::ffi::c_uint
            != 0;
    }
    hw_rx_service();
    if conn != 0 {
        hw_tx_service();
    }
    hw_isr_end(t0);
}
#[cfg_attr(fm1, unsafe(no_mangle))]
pub unsafe extern "C" fn ble_wl82_event_irq() {
    let mut t0: uint32_t = fm1_ticks();
    hwd.isr_t0 = t0;
    ::core::ptr::write_volatile(
        &raw mut fm1_ble_bc.irqs as *mut uint32_t,
        ::core::ptr::read_volatile::<uint32_t>(&raw const fm1_ble_bc.irqs as *const uint32_t)
            .wrapping_add(1),
    );
    fm1_ble_event_ack(0 as uint32_t);
    drv.state as ::core::ffi::c_int == HW_ADV as ::core::ffi::c_int;
    if drv.state as ::core::ffi::c_int == HW_SCAN as ::core::ffi::c_int {
        if fm1_ble_rx_pending(0 as uint32_t) != 0 {
            fm1_ble_rx_ack(0 as uint32_t);
            fm1_ble_compiler_barrier();
            hw_rx_scan();
        }
        hw_scan_event();
        fm1_ble_event_tail(0 as uint32_t);
        hw_isr_end(t0);
        return;
    }
    if drv.state as ::core::ffi::c_int == HW_INIT as ::core::ffi::c_int {
        if fm1_ble_rx_pending(0 as uint32_t) != 0 {
            fm1_ble_rx_ack(0 as uint32_t);
            fm1_ble_compiler_barrier();
            hw_rx_init();
        }
        hw_init_event();
        fm1_ble_event_tail(0 as uint32_t);
        hw_isr_end(t0);
        return;
    }
    if fm1_ble_rx_pending(0 as uint32_t) != 0 {
        fm1_ble_rx_ack(0 as uint32_t);
        hw_rx_service();
    } else if drv.state as ::core::ffi::c_int == HW_ADV as ::core::ffi::c_int {
        hw_rx_adv_late();
    } else if drv.state as ::core::ffi::c_int != HW_OFF as ::core::ffi::c_int
        && ::core::ptr::read_volatile(
            &raw const bb_storage.0.block.cb.rxbufcntl[drv.rx_next as usize],
        ) as ::core::ffi::c_uint
            & 1 as ::core::ffi::c_uint
            != 0
    {
        hw_rx_service();
    }
    hw_event_service();
    fm1_ble_event_tail(0 as uint32_t);
    hw_isr_end(t0);
}
unsafe extern "C" fn ble_hw_wl82_attach() {
    fm1_ble_irq_attach(2 as uint32_t);
    fm1_ble_irqs_hold(1 as ::core::ffi::c_int);
}
unsafe extern "C" fn ble_hw_wl82_start(mut t: *const ble_rf_trims) {
    let mut p: *mut uint8_t = &raw mut bb_storage.0.block.sw as *mut uint8_t;
    let mut i: uint32_t = 0;
    hwd.base = fm1_ticks();
    hwd.us = 0 as uint32_t;
    fm1_ble_step(FM1_BLE_STEP_RF_INIT as ::core::ffi::c_int as uint32_t);
    rfs_rf_up(
        &raw const (*t).x106 as *const uint8_t,
        &raw const (*t).x107 as *const uint8_t,
        &raw const (*t).x108 as *const uint8_t,
        &raw const (*t).x187 as *const uint8_t,
    );
    fm1_ble_step(FM1_BLE_STEP_BB_INIT as ::core::ffi::c_int as uint32_t);
    i = 0 as uint32_t;
    while i < (::core::mem::size_of::<[uint16_t; 8]>() as uint32_t).wrapping_div(2 as uint32_t) {
        ::core::ptr::write_volatile(
            &raw mut bb_storage.0.block.inst[i as usize] as *mut uint16_t,
            0 as uint16_t,
        );
        i = i.wrapping_add(1);
    }
    i = 0 as uint32_t;
    while i
        < (::core::mem::size_of::<ble_bb>() as uint32_t)
            .wrapping_sub(::core::mem::size_of::<[uint16_t; 8]>() as uint32_t)
    {
        *p.offset(i as isize) = 0 as uint8_t;
        i = i.wrapping_add(1);
    }
    rfs_le_ble(
        &raw mut bb_storage.0.block as uintptr_t as uint32_t,
        ::core::mem::size_of::<ble_bb>() as uint32_t,
    );
    drv.state = HW_OFF as ::core::ffi::c_int as uint8_t;
}
unsafe extern "C" fn assigned(mut irq: uint32_t) -> ::core::ffi::c_int {
    return (::core::ptr::read_volatile(
        (0x1eef100 as uint32_t)
            .wrapping_add((4 as uint32_t).wrapping_mul(irq >> 3 as ::core::ffi::c_int))
            as *mut uint32_t,
    ) >> (4 as uint32_t).wrapping_mul(irq & 7 as uint32_t)
        & 1 as uint32_t) as ::core::ffi::c_int;
}
unsafe extern "C" fn hold_radio(mut hold: ::core::ffi::c_int) {
    let mut saved: uint32_t = fm1_ble_irq_save();
    fm1_ble_irqs_hold(hold);
    fm1_set_icfg(saved);
}
#[cfg_attr(fm1, unsafe(no_mangle))]
pub unsafe extern "C" fn fm1_ble_start(mut addr: *mut uint8_t, mut central: uint32_t) -> uint32_t {
    static mut trims: ble_rf_trims = ble_rf_trims {
        x106: [
            11 as ::core::ffi::c_int as uint8_t,
            11 as ::core::ffi::c_int as uint8_t,
        ],
        x107: [
            1 as ::core::ffi::c_int as uint8_t,
            7 as ::core::ffi::c_int as uint8_t,
            4 as ::core::ffi::c_int as uint8_t,
            7 as ::core::ffi::c_int as uint8_t,
            11 as ::core::ffi::c_int as uint8_t,
            1 as ::core::ffi::c_int as uint8_t,
            7 as ::core::ffi::c_int as uint8_t,
        ],
        x108: [0; 20],
        x187: [0; 68],
    };
    let mut saved: uint32_t = fm1_ble_irq_save();
    let mut c1_con: uint32_t =
        ::core::ptr::read_volatile(0x1eee004 as ::core::ffi::c_int as uintptr_t as *mut uint32_t);
    if fm1_ble_cpu1_active() != 0 || c1_con & 0xa as uint32_t == 8 as uint32_t {
        fm1_set_icfg(saved);
        return 1 as uint32_t;
    }
    if assigned(FM1_IRQ_BLE_RX as ::core::ffi::c_int as uint32_t) != 0
        || assigned(FM1_IRQ_BLE_EVENT as ::core::ffi::c_int as uint32_t) != 0
    {
        fm1_set_icfg(saved);
        return 2 as uint32_t;
    }
    ble_hw_wl82_attach();
    fm1_set_icfg(saved);
    fm1_rf_cal_on = 1 as uint8_t;
    ble_hw_wl82_start(&raw const trims);
    if fm1_ble_rf_stat.ran == 0
        || fm1_ble_rf_stat.burst == 0
        || fm1_ble_rf_stat.bad_op as ::core::ffi::c_int != 0
        || fm1_ble_rf_stat.bbp_timeouts != 0
        || fm1_ble_rf_stat.spi_timeouts != 0
        || fm1_rfc_scanned == 0
        || fm1_rfc_trimmed == 0
        || fm1_rfc_scan_rc != 0
        || fm1_rfc_trim_rc != 0
    {
        return 3 as uint32_t;
    }
    let mut i: ::core::ffi::c_uint = 0 as ::core::ffi::c_uint;
    while i < 8 as ::core::ffi::c_uint {
        ble_hw_rand(addr as *mut uint8_t, 6 as uint8_t);
        let ref mut fresh87 = *addr.offset(5 as ::core::ffi::c_int as isize);
        *fresh87 = (*fresh87 as ::core::ffi::c_int | 0xc0 as ::core::ffi::c_int) as uint8_t;
        static mut zero: [uint8_t; 6] = [
            0 as ::core::ffi::c_int as uint8_t,
            0 as ::core::ffi::c_int as uint8_t,
            0 as ::core::ffi::c_int as uint8_t,
            0 as ::core::ffi::c_int as uint8_t,
            0 as ::core::ffi::c_int as uint8_t,
            0xc0 as ::core::ffi::c_int as uint8_t,
        ];
        static mut ones: [uint8_t; 6] = [
            255 as ::core::ffi::c_int as uint8_t,
            255 as ::core::ffi::c_int as uint8_t,
            255 as ::core::ffi::c_int as uint8_t,
            255 as ::core::ffi::c_int as uint8_t,
            255 as ::core::ffi::c_int as uint8_t,
            255 as ::core::ffi::c_int as uint8_t,
        ];
        if ble_eq(
            addr as *const uint8_t,
            &raw const zero as *const uint8_t,
            6 as uint32_t,
        ) != 0
            || ble_eq(
                addr as *const uint8_t,
                &raw const ones as *const uint8_t,
                6 as uint32_t,
            ) != 0
        {
            i = i.wrapping_add(1);
        } else {
            ble_init(addr as *const uint8_t, 1 as uint8_t);
            if central != 0 {
                ble_ll_scan(1 as ::core::ffi::c_int);
            }
            ble_enable(1 as ::core::ffi::c_int);
            hold_radio(0 as ::core::ffi::c_int);
            return 0 as uint32_t;
        }
    }
    return 4 as uint32_t;
}
#[cfg_attr(fm1, unsafe(no_mangle))]
pub unsafe extern "C" fn fm1_ble_stop() {
    hold_radio(1 as ::core::ffi::c_int);
    ble_enable(0 as ::core::ffi::c_int);
    if ble_connected() != 0 {
        ll_close_by(
            BLE_ERR_LOCAL_HOST as ::core::ffi::c_int as uint8_t,
            BDC_LOCAL as ::core::ffi::c_int as uint8_t,
        );
    }
}
#[cfg_attr(fm1, unsafe(no_mangle))]
pub unsafe extern "C" fn fm1_ble_report(mut pdu: *mut uint8_t) -> uint32_t {
    let mut rssi: uint16_t = 0;
    return ble_ll_scan_take(pdu as *mut uint8_t, &raw mut rssi) as uint32_t;
}
#[cfg_attr(fm1, unsafe(no_mangle))]
pub unsafe extern "C" fn fm1_ble_connect(
    mut addr: *const uint8_t,
    mut random: uint32_t,
) -> uint32_t {
    let mut peer: ble_peer = ble_peer {
        addr: [0; 6],
        addr_rand: (random != 0 as uint32_t) as ::core::ffi::c_int as uint8_t,
        bonded: 0,
        sec: 0,
        ltk: [0; 16],
        rand: [0; 8],
        ediv: 0,
    };
    ble_cpy(
        &raw mut peer.addr as *mut uint8_t,
        addr as *const uint8_t,
        6 as uint32_t,
    );
    hold_radio(1 as ::core::ffi::c_int);
    if ble_central_fail() as ::core::ffi::c_int == BLE_CF_KEY as ::core::ffi::c_int {
        remembered.bonded = 0 as uint8_t;
    }
    if remembered.bonded as ::core::ffi::c_int != 0
        && remembered.addr_rand as ::core::ffi::c_int == peer.addr_rand as ::core::ffi::c_int
        && ble_eq(
            &raw mut remembered.addr as *mut uint8_t,
            &raw mut peer.addr as *mut uint8_t,
            6 as uint32_t,
        ) != 0
    {
        peer = remembered;
    }
    let mut started: ::core::ffi::c_int =
        (ble_ll_scanning() != 0 && ble_central_connect(&raw mut peer) != 0) as ::core::ffi::c_int;
    if started != 0 {
        ::core::ptr::write_volatile(
            &raw mut bscan.r as *mut uint32_t,
            ::core::ptr::read_volatile(&raw const bscan.w),
        );
        ble_app_state();
    }
    hold_radio(0 as ::core::ffi::c_int);
    return started as uint32_t;
}
#[cfg_attr(fm1, unsafe(no_mangle))]
pub unsafe extern "C" fn fm1_ble_cancel() {
    hold_radio(1 as ::core::ffi::c_int);
    let mut initiating: ::core::ffi::c_int = ble_ll_initiating();
    ble_central_cancel();
    if initiating != 0 {
        ble_app_state();
    }
    hold_radio(0 as ::core::ffi::c_int);
}
#[cfg_attr(fm1, unsafe(no_mangle))]
pub unsafe extern "C" fn fm1_ble_failure() -> uint32_t {
    hold_radio(1 as ::core::ffi::c_int);
    let mut failure: uint32_t = ble_central_fail() as uint32_t
        | (ble_central_code() as uint32_t) << 8 as ::core::ffi::c_int;
    hold_radio(0 as ::core::ffi::c_int);
    return failure;
}
#[cfg_attr(fm1, unsafe(no_mangle))]
pub unsafe extern "C" fn fm1_ble_encrypted() -> uint32_t {
    hold_radio(1 as ::core::ffi::c_int);
    let mut encrypted: uint32_t = ble_ll_encrypted() as uint32_t;
    hold_radio(0 as ::core::ffi::c_int);
    return encrypted;
}
#[cfg_attr(fm1, unsafe(no_mangle))]
pub unsafe extern "C" fn fm1_ble_passkey() -> uint32_t {
    hold_radio(1 as ::core::ffi::c_int);
    let mut passkey: uint32_t = ble_central_passkey();
    hold_radio(0 as ::core::ffi::c_int);
    return passkey;
}

#[cfg(test)]
mod tests;
