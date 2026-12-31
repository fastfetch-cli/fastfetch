/* SPDX-License-Identifier: (GPL-2.0-only OR MIT) WITH Linux-syscall-note */
/*
 * Copyright (C) Aurora Silicon Contributors
 *
 * Aurora GPU UAPI 3 (DRM driver "aurora-agx" 3.3) — clean-slate Apple Silicon AGX DRM UAPI.
 *
 * Design invariants (always-on, never feature-negotiated):
 * - Async shared-memory submission rings mapped per queue (zero payload copy_from_user).
 * - Read-only per-VM status page and per-queue progress page (zero status/query ioctls).
 * - Per-stage (TA, fragment) waits on the queue's previous render or compute.
 * - Synchronous, single-lock, single-TLBI batched VM_BIND with zero/scratch sparse tiles.
 * - Per-packet commit in KICK: a retried KICK goes on where it stopped, a refused one
 *   changes nothing, and a failed one gives its out_syncs a fence carrying the failure
 *   (see struct drm_aurora_kick).
 * - Cumulative timeline syncobj outputs and kernel-side duplicate-wait coalescing.
 * - Native multi-pair render and multi-channel compute scheduling in kernel.
 */

#ifndef _AURORA_DRM_H_
#define _AURORA_DRM_H_

#include <stdint.h>

#define DRM_AURORA_GET_INFO 0x00

struct drm_aurora_device_info {
	/** Input: size of caller buffer. Output: bytes written by kernel. */
	__u32 size;
	__u32 flags;

	/* Silicon & firmware identity */
	__u32 gpu_generation;		/* 13, 14, 15, 16, 17, 18 */
	__u32 gpu_variant;		/* ASCII 'G', 'P', 'S', 'C', 'D' */
	__u32 gpu_revision;		/* Silicon revision (A0, B0, B1, ...) */
	__u32 hal_generation;		/* 100 (classic), 200, 300, 400 */
	__u32 chip_id;			/* e.g. 0x6050, 0x8140, 0x6030 */
	__u32 sched_tier;		/* enum drm_aurora_sched_tier */

	__u32 fw_abi_major;		/* e.g. 26 or 27 */
	__u32 fw_abi_minor;		/* e.g. 6 or 2 */
	__u32 fw_abi_patch;		/* e.g. 2 or 0 */
	__u32 pad0;

	/* Dynamic hardware topology (from DT/ADT, never hardcoded) */
	__u32 num_dies;
	__u32 num_clusters_total;
	__u32 num_cores_per_cluster;
	__u32 num_cores_total;
	__u64 core_masks[64];

	/* Virtual address geometry & page size */
	__u32 vm_page_size;		/* 16384 */
	__u32 max_tile_buffer_bytes;	/* 32768, 49152, 65536, ... */
	__u64 vm_start;
	__u64 vm_end;
	__u64 vm_kernel_min_size;
	__u64 sparse_ro_offset;		/* Non-zero if HW uses split RO sparse shadow */

	/* Scheduling & memory limits */
	__u32 max_queues;
	__u32 max_in_flight;
	__u32 max_mesh_workgroups;
	__u32 min_submit_ring_bytes;
	__u32 max_submit_ring_bytes;
	__u32 default_submit_ring_bytes;
	__u64 memory_limit;
	__u64 client_memory_limit;
	__u64 timestamp_freq_hz;

	/* Dynamic capabilities & backward-compatible extensions */
	__u64 caps;			/* enum drm_aurora_cap_flags */
	__u64 feat_compat;		/* enum drm_aurora_feat_compat_flags */
};

enum {
	DRM_IOCTL_AURORA_GET_INFO =
		DRM_IOWR(DRM_COMMAND_BASE + DRM_AURORA_GET_INFO, struct drm_aurora_device_info),
};

#endif
