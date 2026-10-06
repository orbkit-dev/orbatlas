/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * A module with two globals of one structure (ATL-40), as libkernel's fn_16ff0 fills two sysctl
 * MIB caches: each a pointer to its name, the count of its MIB and the MIB itself, the name read,
 * the MIB passed by its address, the count written. Built by atlas-testkit's
 * sce::build_instances, never read off a console.
 *
 *   gInstancesTotal  a MibCache whose name points at "vm.budget.total".
 *   gInstancesAvail  a MibCache whose name points at "vm.budget.avail".
 *   gInstancesOther  a 56-byte buffer read as two ints (a control: it is no MibCache).
 *
 *   sceInstancesInit  fills both caches by sceInstancesLookup, an import.
 *   sceInstancesPeek  reads the buffer.
 */
#include <stdint.h>

struct InstancesModuleParam {
	uint64_t size;
	uint32_t magic;
	uint32_t version;
	uint64_t sdk_version;
};
__attribute__((section(".data.sce_module_param"), aligned(16), used))
static struct InstancesModuleParam instances_module_param = {
	sizeof instances_module_param, 0x3c13f4bf, 1, 0x01000051,
};

/* Read through the GOT, so .got is not empty (sce.rs says why). */
extern int32_t gInstancesExternal;
/* Called through the PLT, so the image has one. */
extern uint32_t sceInstancesLookup(const char *name, int32_t *mib);

struct MibCache {
	const char *name;
	uint32_t count;
	int32_t mib[11];
};

__attribute__((visibility("hidden"))) struct MibCache gInstancesTotal = { "vm.budget.total", 0, { 0 } };
__attribute__((visibility("hidden"))) struct MibCache gInstancesAvail = { "vm.budget.avail", 0, { 0 } };
__attribute__((visibility("hidden"))) int32_t gInstancesOther[14] = { 1, 2 };

int sceInstancesInit(void)
{
	gInstancesTotal.count = sceInstancesLookup(gInstancesTotal.name, gInstancesTotal.mib);
	gInstancesAvail.count = sceInstancesLookup(gInstancesAvail.name, gInstancesAvail.mib);
	return gInstancesExternal;
}

int sceInstancesPeek(void)
{
	return gInstancesOther[0] + gInstancesOther[1];
}

void _init(void) {}
void _fini(void) {}
