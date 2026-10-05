/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * A module whose globals hold pointers its own data initialises (ATL-28), as libkernel's
 * fn_16ff0 reads the sysctl names it passes to strchr from initialised data. Built by
 * atlas-testkit's sce::build_cells, never read off a console.
 *
 *   gCellsName     a pointer to "vm.budget" nothing writes: the C may show the string.
 *   gCellsRun      a pointer to sceCellsTwice nothing writes: the C may show the function.
 *   gCellsWritten  a pointer to "kern.old" that sceCellsSet writes (a control).
 *   gCellsBss      a pointer in .bss, zero fill, which nothing writes (a control).
 *
 *   sceCellsLength  the length of gCellsName's string, plus gCellsRun(3).
 *   sceCellsRead    the first characters of gCellsWritten's and gCellsBss's strings.
 *   sceCellsSet     writes gCellsWritten.
 */
#include <stdint.h>

struct CellsModuleParam {
	uint64_t size;
	uint32_t magic;
	uint32_t version;
	uint64_t sdk_version;
};
__attribute__((section(".data.sce_module_param"), aligned(16), used))
static struct CellsModuleParam cells_module_param = {
	sizeof cells_module_param, 0x3c13f4bf, 1, 0x01000051,
};

/* Read through the GOT, so .got is not empty (sce.rs says why). */
extern int32_t gCellsExternal;
/* Called through the PLT, so the image has one. */
extern int sceCellsElsewhere(int x);

int sceCellsTwice(int x)
{
	return sceCellsElsewhere(x * 2) + gCellsExternal;
}

static const char *volatile gCellsName = "vm.budget";
static int (*volatile gCellsRun)(int) = sceCellsTwice;
static const char *volatile gCellsWritten = "kern.old";
static const char *volatile gCellsBss;

int sceCellsLength(void)
{
	const char *p = gCellsName;
	int n = 0;
	while (p[n] != 0)
		n++;
	return n + gCellsRun(3);
}

int sceCellsRead(void)
{
	const char *b = gCellsBss;
	return gCellsWritten[0] + (b != 0 ? b[0] : 0) + gCellsExternal;
}

void sceCellsSet(const char *p)
{
	gCellsWritten = p;
}

void _init(void) {}
void _fini(void) {}
