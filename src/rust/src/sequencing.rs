//! Rust port of `src/lib_ccx/sequencing.c`.
//!
//! HDCC caption reordering for containers that carry B-Frames (H.264 in
//! MP4/MKV/TS, MPEG-2 PES in TS/PS). Captions arrive attached to the
//! *decode* order of the pictures, but must be emitted in *display* order.
//! Every caption block is therefore buffered in a slot indexed by its
//! sequence number relative to the current anchor (I/P) frame, and the whole
//! buffer is flushed in slot order by [`process_hdcc`].
//!
//! The public C entry points keep their original names in `sequencing.c`,
//! which delegates to the `ccxr_*` functions below when Rust is enabled.
//! The Rust call sites use the same names through this module.

use std::os::raw::{c_char, c_int, c_uchar};

use crate::bindings::{
    cc_subtitle, ccx_bufferdata_type_CCX_H264, ccx_bufferdata_type_CCX_PES, encoder_ctx,
    lib_cc_decode, LLONG,
};

/// `CCX_DMT_VERBOSE` from `src/lib_ccx/ccx_common_constants.h`.
const CCX_DMT_VERBOSE: LLONG = 8;

/// `MAXBFRAMES` from `src/lib_ccx/ccx_decoders_structs.h`: the maximum number
/// of B-Frames that may sit between two anchor frames.
const MAXBFRAMES: i32 = 50;

#[cfg(not(test))]
extern "C" {
    /// `dbg_print()` from `src/lib_ccx/ccx_common_common.c`. Variadic, so it
    /// cannot go through the bindgen allowlist.
    fn dbg_print(mask: LLONG, fmt: *const c_char, ...);
    /// `process_cc_data()` from `src/lib_ccx/ccx_decoders_common.c`.
    fn process_cc_data(
        enc_ctx: *mut encoder_ctx,
        ctx: *mut lib_cc_decode,
        cc_data: *mut c_uchar,
        cc_count: c_int,
        sub: *mut cc_subtitle,
    ) -> c_int;
}

#[cfg(test)]
unsafe extern "C" fn dbg_print(_mask: LLONG, _fmt: *const c_char, _: ...) {}

#[cfg(test)]
unsafe extern "C" fn process_cc_data(
    _enc_ctx: *mut encoder_ctx,
    _ctx: *mut lib_cc_decode,
    cc_data: *mut c_uchar,
    cc_count: c_int,
    _sub: *mut cc_subtitle,
) -> c_int {
    // Record the flush order so the tests can assert on it.
    let len = (cc_count as usize) * 3;
    let bytes = std::slice::from_raw_parts(cc_data, len).to_vec();
    crate::sequencing::TEST_FLUSHES.with(|log| log.borrow_mut().push(bytes));
    cc_count
}

/// Number of slots in the reorder buffer, i.e. `SORTBUF`.
#[inline]
fn sortbuf(ctx: &lib_cc_decode) -> usize {
    ctx.cc_data_count.len()
}

/// Size of one slot in bytes, i.e. `HDCC_MAX_TRIPLETS_PER_SLOT * 3 + 1`.
#[inline]
fn slot_len(ctx: &lib_cc_decode) -> usize {
    ctx.cc_data_pkts[0].len()
}

/// Clear every buffered caption block and forget the buffered flag.
///
/// Mirrors `init_hdcc()`.
///
/// # Safety
///
/// `ctx` must be a valid, non-null `*mut lib_cc_decode`.
pub unsafe fn init_hdcc(ctx: *mut lib_cc_decode) {
    if ctx.is_null() {
        return;
    }
    let ctx = &mut *ctx;
    for (count, fts) in ctx.cc_data_count.iter_mut().zip(ctx.cc_fts.iter_mut()) {
        *count = 0;
        *fts = 0;
    }
    let len = slot_len(ctx);
    for slot in ctx.cc_data_pkts.iter_mut() {
        for byte in slot[..len].iter_mut() {
            *byte = 0;
        }
    }
    ctx.has_ccdata_buffered = 0;
}

/// Set a new anchor frame that the following B-Frames refer to.
///
/// Mirrors `anchor_hdcc()`.
///
/// # Safety
///
/// `ctx` must be a valid, non-null `*mut lib_cc_decode`.
pub unsafe fn anchor_hdcc(ctx: *mut lib_cc_decode, seq: c_int) {
    if ctx.is_null() {
        return;
    }
    (*ctx).anchor_seq_number = seq;
}

/// Buffer caption blocks for later sorting/flushing.
///
/// Mirrors `store_hdcc()`.
///
/// # Safety
///
/// `dec_ctx` must be a valid, non-null `*mut lib_cc_decode`, and `cc_data` must
/// either be null or point to at least `cc_count * 3 + 1` readable bytes.
pub unsafe fn store_hdcc(
    enc_ctx: *mut encoder_ctx,
    dec_ctx: *mut lib_cc_decode,
    cc_data: *mut c_uchar,
    cc_count: c_int,
    sequence_number: c_int,
    mut current_fts_now: LLONG,
    sub: *mut cc_subtitle,
) {
    if dec_ctx.is_null() {
        return;
    }

    // Uninitialized?
    if (*dec_ctx).anchor_seq_number < 0 {
        anchor_hdcc(dec_ctx, sequence_number);
    }

    let mut seq_index = sequence_number - (*dec_ctx).anchor_seq_number + MAXBFRAMES;

    if seq_index < 0 || seq_index > 2 * MAXBFRAMES {
        // Maybe missing an anchor frame - try to recover
        dbg_print(
            CCX_DMT_VERBOSE,
            b"Too many B-frames, or missing anchor frame. Trying to recover ..\n\0"
                .as_ptr()
                .cast(),
        );

        process_hdcc(enc_ctx, dec_ctx, sub);
        anchor_hdcc(dec_ctx, sequence_number);
        seq_index = sequence_number - (*dec_ctx).anchor_seq_number + MAXBFRAMES;
    }

    (*dec_ctx).has_ccdata_buffered = 1;

    // In GOP mode the fts is set only once for the whole GOP. Recreate
    // the right time according to the sequence number.
    if *std::ptr::addr_of!(crate::ccx_options.use_gop_as_pts) == 1 {
        current_fts_now += (sequence_number as f64 * 1000.0 / crate::current_fps) as LLONG;
    }

    if cc_count != 0 {
        if !cc_data.is_null() {
            let slot = seq_index as usize;
            if (*dec_ctx).cc_data_count[slot] > 0 {
                // Flush buffered cc blocks before storing new ones if fts has changed
                if (*dec_ctx).has_ccdata_buffered != 0 && (*dec_ctx).cc_fts[slot] != current_fts_now
                {
                    process_hdcc(enc_ctx, dec_ctx, sub);
                }
            }
            (*dec_ctx).cc_fts[slot] = current_fts_now; // CFS: Maybe do even if there's no data?

            // Overwrite, don't append: a picture can carry the same 608 data
            // twice, e.g. as SCTE-20 followed by GA94 user data. Appending
            // would duplicate every caption character.
            (*dec_ctx).cc_data_count[slot] = 0;
            // memcpy(dst, cc_data, cc_count * 3 + 1)
            let len = (cc_count as usize) * 3 + 1;
            let dst = &mut (&mut (*dec_ctx).cc_data_pkts[slot])[..len];
            std::ptr::copy_nonoverlapping(cc_data, dst.as_mut_ptr(), len);
        }
        (*dec_ctx).cc_data_count[seq_index as usize] += cc_count;
    }
}

/// Sort/flush the caption block buffer.
///
/// Mirrors `process_hdcc()`.
///
/// # Safety
///
/// `dec_ctx` must be a valid, non-null `*mut lib_cc_decode` with a non-null
/// `timing` pointer.
pub unsafe fn process_hdcc(
    enc_ctx: *mut encoder_ctx,
    dec_ctx: *mut lib_cc_decode,
    sub: *mut cc_subtitle,
) {
    if dec_ctx.is_null() {
        return;
    }

    // `timing` is dereferenced unconditionally in the C version. Guarding it
    // here only turns a null-deref crash into a no-op; valid streams always
    // have a timing context.
    if (*dec_ctx).timing.is_null() {
        return;
    }

    // Remember the current value
    let store_fts_now = (*(*dec_ctx).timing).fts_now;
    let mut reset_cb: c_int = -1;

    dbg_print(
        CCX_DMT_VERBOSE,
        b"Flush HD caption blocks\n\0".as_ptr().cast(),
    );

    let n = sortbuf(&*dec_ctx);

    for seq in 0..n {
        // For container formats (H.264 in MP4/MKV/TS, MPEG-2 PES in TS/PS),
        // reset cb_field counters before processing each frame's captions.
        // Container formats associate all captions with the frame's PTS directly,
        // so the sub-frame cb_field offset is not meaningful.
        if (*dec_ctx).in_bufferdatatype == ccx_bufferdata_type_CCX_H264
            || (*dec_ctx).in_bufferdatatype == ccx_bufferdata_type_CCX_PES
        {
            reset_cb = 1;
        }

        // If fts_now is unchanged we rely on cc block counting,
        // otherwise reset counters as they get changed by do_cb()
        // below. This only happens when current_pts does not get
        // updated, like it used do happen for elementary streams.
        // Since use_gop_as_pts this is not needed anymore, but left
        // here for posterity.
        if reset_cb < 0
            && (*dec_ctx).cc_fts[seq] != 0
            && seq < n - 1
            && (*dec_ctx).cc_fts[seq + 1] != 0
        {
            if (*dec_ctx).cc_fts[seq] != (*dec_ctx).cc_fts[seq + 1] {
                reset_cb = 1;
            } else {
                reset_cb = 0;
            }
        }
        if reset_cb == 1 {
            crate::cb_field1 = 0;
            crate::cb_field2 = 0;
            crate::cb_708 = 0;
        }

        // Skip sequence numbers without data
        if (*dec_ctx).cc_data_count[seq] == 0 {
            continue;
        }

        if (*dec_ctx).cc_data_pkts[seq][(*dec_ctx).cc_data_count[seq] as usize * 3] != 0xFF {
            // This is not optional. Something is wrong.
            dbg_print(
                CCX_DMT_VERBOSE,
                b"Missing 0xFF marker at end\n\0".as_ptr().cast(),
            );
            // A "continue;" here would ignore this caption, but we
            // process it.
        }

        // Re-create original time
        (*(*dec_ctx).timing).fts_now = (*dec_ctx).cc_fts[seq];
        process_cc_data(
            enc_ctx,
            dec_ctx,
            (*dec_ctx).cc_data_pkts[seq].as_mut_ptr(),
            (*dec_ctx).cc_data_count[seq],
            sub,
        );
    }

    // Restore the value
    (*(*dec_ctx).timing).fts_now = store_fts_now;

    // Now that we are done, clean up.
    init_hdcc(dec_ctx);
}

// =============================================================================
// C ABI entry points
// =============================================================================
//
// `sequencing.c` keeps the original function names and forwards to these when
// Rust is enabled, so no C call site has to change.

/// # Safety
///
/// `ctx` must be a valid `*mut lib_cc_decode`.
#[no_mangle]
pub unsafe extern "C" fn ccxr_init_hdcc(ctx: *mut lib_cc_decode) {
    init_hdcc(ctx)
}

/// # Safety
///
/// All pointers must be valid for the duration of the call; `cc_data` must
/// point to at least `cc_count * 3 + 1` bytes.
#[no_mangle]
pub unsafe extern "C" fn ccxr_store_hdcc(
    enc_ctx: *mut encoder_ctx,
    dec_ctx: *mut lib_cc_decode,
    cc_data: *mut c_uchar,
    cc_count: c_int,
    sequence_number: c_int,
    current_fts_now: LLONG,
    sub: *mut cc_subtitle,
) {
    store_hdcc(
        enc_ctx,
        dec_ctx,
        cc_data,
        cc_count,
        sequence_number,
        current_fts_now,
        sub,
    )
}

/// # Safety
///
/// `ctx` must be a valid `*mut lib_cc_decode`.
#[no_mangle]
pub unsafe extern "C" fn ccxr_anchor_hdcc(ctx: *mut lib_cc_decode, seq: c_int) {
    anchor_hdcc(ctx, seq)
}

/// # Safety
///
/// All pointers must be valid for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn ccxr_process_hdcc(
    enc_ctx: *mut encoder_ctx,
    dec_ctx: *mut lib_cc_decode,
    sub: *mut cc_subtitle,
) {
    process_hdcc(enc_ctx, dec_ctx, sub)
}

#[cfg(test)]
thread_local! {
    // Flush log written by the `process_cc_data` mock.
    pub static TEST_FLUSHES: std::cell::RefCell<Vec<Vec<u8>>> =
        std::cell::RefCell::new(Vec::new());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bindings::ccx_common_timing_ctx;

    /// A `lib_cc_decode` with a valid timing context attached.
    ///
    /// The timing context is boxed so that the pointer stored in
    /// `ctx.timing` stays valid after this function returns.
    fn test_ctx() -> (lib_cc_decode, Box<ccx_common_timing_ctx>) {
        let mut ctx = lib_cc_decode::default();
        let mut timing = Box::new(ccx_common_timing_ctx::default());
        timing.fts_now = 1234;
        ctx.timing = &mut *timing as *mut ccx_common_timing_ctx;
        // A negative anchor means "uninitialised", as in the C code.
        ctx.anchor_seq_number = -1;
        (ctx, timing)
    }

    fn take_flushes() -> Vec<Vec<u8>> {
        TEST_FLUSHES.with(|log| std::mem::take(&mut *log.borrow_mut()))
    }

    /// A cc_data block of `cc_count` triplets, terminated by the 0xFF marker
    /// the C code expects, with every byte set to `tag` so the tests can tell
    /// the blocks apart.
    fn cc_block(tag: u8, cc_count: usize) -> Vec<u8> {
        let mut v = vec![tag; cc_count * 3];
        v.push(0xFF);
        v
    }

    #[test]
    fn sortbuf_matches_c_layout() {
        let (ctx, _timing) = test_ctx();
        assert_eq!(ctx.cc_data_count.len(), 2 * MAXBFRAMES as usize + 1);
        assert_eq!(ctx.cc_data_pkts[0].len(), 310 * 3 + 1);
    }

    #[test]
    fn init_hdcc_clears_every_slot() {
        let (mut ctx, _timing) = test_ctx();
        for j in 0..ctx.cc_data_count.len() {
            ctx.cc_data_count[j] = 7;
            ctx.cc_fts[j] = 99;
            ctx.cc_data_pkts[j][0] = 0xAA;
        }
        ctx.has_ccdata_buffered = 1;

        unsafe { init_hdcc(&mut ctx as *mut _) };

        assert_eq!(ctx.has_ccdata_buffered, 0);
        for j in 0..ctx.cc_data_count.len() {
            assert_eq!(ctx.cc_data_count[j], 0, "count[{j}]");
            assert_eq!(ctx.cc_fts[j], 0, "fts[{j}]");
            assert!(ctx.cc_data_pkts[j].iter().all(|&b| b == 0), "pkt[{}]", j);
        }
    }

    #[test]
    fn anchor_hdcc_stores_the_sequence_number() {
        let (mut ctx, _timing) = test_ctx();
        unsafe { anchor_hdcc(&mut ctx as *mut _, 42) };
        assert_eq!(ctx.anchor_seq_number, 42);
    }

    #[test]
    fn store_hdcc_anchors_when_uninitialised() {
        let (mut ctx, _timing) = test_ctx();
        let mut data = cc_block(0x11, 1);

        unsafe {
            store_hdcc(
                std::ptr::null_mut(),
                &mut ctx as *mut _,
                data.as_mut_ptr(),
                1,
                5,
                100,
                std::ptr::null_mut(),
            )
        };

        // The anchor was set to the first sequence number seen.
        assert_eq!(ctx.anchor_seq_number, 5);
        // ... so the block lands in the middle slot.
        let slot = MAXBFRAMES as usize;
        assert_eq!(ctx.cc_data_count[slot], 1);
        assert_eq!(ctx.cc_fts[slot], 100);
        assert_eq!(ctx.cc_data_pkts[slot][0], 0x11);
        assert_eq!(ctx.has_ccdata_buffered, 1);
    }

    #[test]
    fn store_hdcc_maps_sequence_numbers_to_slots() {
        let (mut ctx, _timing) = test_ctx();
        ctx.anchor_seq_number = 10;
        let mut before = cc_block(0x01, 1);
        let mut at = cc_block(0x02, 1);
        let mut after = cc_block(0x03, 1);

        unsafe {
            store_hdcc(
                std::ptr::null_mut(),
                &mut ctx as *mut _,
                before.as_mut_ptr(),
                1,
                9,
                900,
                std::ptr::null_mut(),
            );
            store_hdcc(
                std::ptr::null_mut(),
                &mut ctx as *mut _,
                at.as_mut_ptr(),
                1,
                10,
                1000,
                std::ptr::null_mut(),
            );
            store_hdcc(
                std::ptr::null_mut(),
                &mut ctx as *mut _,
                after.as_mut_ptr(),
                1,
                11,
                1100,
                std::ptr::null_mut(),
            );
        };

        assert_eq!(ctx.cc_data_count[MAXBFRAMES as usize - 1], 1);
        assert_eq!(ctx.cc_data_pkts[MAXBFRAMES as usize - 1][0], 0x01);
        assert_eq!(ctx.cc_data_count[MAXBFRAMES as usize], 1);
        assert_eq!(ctx.cc_data_pkts[MAXBFRAMES as usize][0], 0x02);
        assert_eq!(ctx.cc_data_count[MAXBFRAMES as usize + 1], 1);
        assert_eq!(ctx.cc_data_pkts[MAXBFRAMES as usize + 1][0], 0x03);
    }

    #[test]
    fn store_hdcc_overwrites_instead_of_appending() {
        let (mut ctx, _timing) = test_ctx();
        ctx.anchor_seq_number = 0;
        let mut first = cc_block(0x01, 2);
        let mut second = cc_block(0x02, 3);
        let slot = MAXBFRAMES as usize;

        unsafe {
            store_hdcc(
                std::ptr::null_mut(),
                &mut ctx as *mut _,
                first.as_mut_ptr(),
                2,
                0,
                100,
                std::ptr::null_mut(),
            );
            // Same fts, so no flush in between: the second block replaces the first.
            store_hdcc(
                std::ptr::null_mut(),
                &mut ctx as *mut _,
                second.as_mut_ptr(),
                3,
                0,
                100,
                std::ptr::null_mut(),
            );
        };

        assert_eq!(ctx.cc_data_count[slot], 3);
        assert_eq!(ctx.cc_data_pkts[slot][0], 0x02);
    }

    #[test]
    fn store_hdcc_flushes_when_the_fts_changes() {
        let (mut ctx, _timing) = test_ctx();
        ctx.anchor_seq_number = 0;
        let slot = MAXBFRAMES as usize;
        let mut first = cc_block(0x01, 1);
        let mut second = cc_block(0x02, 1);

        unsafe {
            store_hdcc(
                std::ptr::null_mut(),
                &mut ctx as *mut _,
                first.as_mut_ptr(),
                1,
                0,
                100,
                std::ptr::null_mut(),
            );
            store_hdcc(
                std::ptr::null_mut(),
                &mut ctx as *mut _,
                second.as_mut_ptr(),
                1,
                0,
                200,
                std::ptr::null_mut(),
            );
        };

        // The first block was flushed, the second is still buffered.
        let flushes = take_flushes();
        assert_eq!(flushes.len(), 1);
        assert_eq!(flushes[0][0], 0x01);
        assert_eq!(ctx.cc_data_count[slot], 1);
        assert_eq!(ctx.cc_data_pkts[slot][0], 0x02);
        assert_eq!(ctx.cc_fts[slot], 200);
    }

    #[test]
    fn store_hdcc_replaces_the_anchor_when_out_of_range() {
        let (mut ctx, _timing) = test_ctx();
        ctx.anchor_seq_number = 0;
        let slot = MAXBFRAMES as usize;
        let mut far = cc_block(0x0F, 1);

        unsafe {
            store_hdcc(
                std::ptr::null_mut(),
                &mut ctx as *mut _,
                far.as_mut_ptr(),
                1,
                1000,
                500,
                std::ptr::null_mut(),
            );
        };

        // 1000 is far outside the window, so the anchor moved and the block
        // landed in the middle slot instead of past the end of the array.
        assert_eq!(ctx.anchor_seq_number, 1000);
        assert_eq!(ctx.cc_data_count[slot], 1);
        assert_eq!(ctx.cc_data_pkts[slot][0], 0x0F);
        assert_eq!(ctx.cc_fts[slot], 500);
    }

    #[test]
    fn store_hdcc_ignores_a_null_data_pointer() {
        let (mut ctx, _timing) = test_ctx();
        ctx.anchor_seq_number = 0;
        let slot = MAXBFRAMES as usize;

        unsafe {
            store_hdcc(
                std::ptr::null_mut(),
                &mut ctx as *mut _,
                std::ptr::null_mut(),
                4,
                0,
                100,
                std::ptr::null_mut(),
            );
        };

        assert_eq!(ctx.cc_data_count[slot], 4);
        assert_eq!(ctx.cc_fts[slot], 0);
    }

    #[test]
    fn process_hdcc_flushes_in_slot_order() {
        let (mut ctx, _timing) = test_ctx();
        ctx.anchor_seq_number = 0;
        let mut before = cc_block(0x01, 1);
        let mut at = cc_block(0x02, 1);
        let mut after = cc_block(0x03, 1);

        unsafe {
            store_hdcc(
                std::ptr::null_mut(),
                &mut ctx as *mut _,
                after.as_mut_ptr(),
                1,
                1,
                300,
                std::ptr::null_mut(),
            );
            store_hdcc(
                std::ptr::null_mut(),
                &mut ctx as *mut _,
                before.as_mut_ptr(),
                1,
                -1,
                100,
                std::ptr::null_mut(),
            );
            store_hdcc(
                std::ptr::null_mut(),
                &mut ctx as *mut _,
                at.as_mut_ptr(),
                1,
                0,
                200,
                std::ptr::null_mut(),
            );
        };
        take_flushes();

        unsafe {
            process_hdcc(
                std::ptr::null_mut(),
                &mut ctx as *mut _,
                std::ptr::null_mut(),
            )
        };

        let flushes = take_flushes();
        let order: Vec<u8> = flushes.iter().map(|b| b[0]).collect();
        assert_eq!(order, [0x01, 0x02, 0x03]);
    }

    #[test]
    fn process_hdcc_restores_the_fts_and_clears_the_buffer() {
        let (mut ctx, mut timing) = test_ctx();
        ctx.anchor_seq_number = 0;
        timing.fts_now = 4321;
        let mut data = cc_block(0x05, 1);

        unsafe {
            store_hdcc(
                std::ptr::null_mut(),
                &mut ctx as *mut _,
                data.as_mut_ptr(),
                1,
                0,
                100,
                std::ptr::null_mut(),
            );
            process_hdcc(
                std::ptr::null_mut(),
                &mut ctx as *mut _,
                std::ptr::null_mut(),
            );
        };

        assert_eq!(timing.fts_now, 4321);
        assert_eq!(ctx.has_ccdata_buffered, 0);
        assert!(ctx.cc_data_count.iter().all(|&c| c == 0));
    }

    #[test]
    fn process_hdcc_skips_empty_slots() {
        let (mut ctx, _timing) = test_ctx();
        ctx.anchor_seq_number = 0;
        let mut data = cc_block(0x06, 1);
        unsafe {
            store_hdcc(
                std::ptr::null_mut(),
                &mut ctx as *mut _,
                data.as_mut_ptr(),
                1,
                0,
                100,
                std::ptr::null_mut(),
            );
        };
        take_flushes();

        unsafe {
            process_hdcc(
                std::ptr::null_mut(),
                &mut ctx as *mut _,
                std::ptr::null_mut(),
            )
        };

        // Only the single occupied slot produced a flush.
        assert_eq!(take_flushes().len(), 1);
    }

    #[test]
    fn process_hdcc_without_a_timing_context_is_a_no_op() {
        let (mut ctx, _timing) = test_ctx();
        ctx.timing = std::ptr::null_mut();
        ctx.anchor_seq_number = 0;
        let mut data = cc_block(0x07, 1);
        unsafe {
            store_hdcc(
                std::ptr::null_mut(),
                &mut ctx as *mut _,
                data.as_mut_ptr(),
                1,
                0,
                100,
                std::ptr::null_mut(),
            );
        };
        take_flushes();

        unsafe {
            process_hdcc(
                std::ptr::null_mut(),
                &mut ctx as *mut _,
                std::ptr::null_mut(),
            )
        };

        assert!(take_flushes().is_empty());
        // The buffer is left untouched.
        assert_eq!(ctx.cc_data_count[MAXBFRAMES as usize], 1);
    }

    #[test]
    fn c_abis_are_reachable() {
        // The `ccxr_*` symbols are what `sequencing.c` links against.
        let (mut ctx, _timing) = test_ctx();
        unsafe {
            ccxr_anchor_hdcc(&mut ctx as *mut _, 3);
            assert_eq!(ctx.anchor_seq_number, 3);
            ccxr_init_hdcc(&mut ctx as *mut _);
            assert_eq!(ctx.anchor_seq_number, 3); // init does not touch the anchor
        }
    }
}
