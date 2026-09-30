/* Copyright (c) 2026 Mikołaj Mikołajczyk
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * Carried here from orbsdk's sysroot/ldscripts/orbis.ld at 9e49961, the owner's own, so that the test
 * module is linked without an orbsdk checkout (ABI-50, decision-16). Its sha256 is pinned in pins.toml.
 *
 * Linker script for PlayStation 4 executables and PRX modules, for ld.lld: -pie for an executable
 * and -shared -Bsymbolic for a module (ORB-62, decision-24). The layout below is the same for both;
 * only the link mode and the crt object differ.
 * Written from the ELF gABI and the facts in doc-9, not derived from any other script. ORB-4.
 *
 * The segments come from lld's own rules for section flags (with --no-rosegment): text, then
 * RELRO, then read-write data. Each starts on a 16 KiB page, the kernel's (ORBIS_ABI_PAGE_SIZE).
 */
OUTPUT_FORMAT("elf64-x86-64")
OUTPUT_ARCH(i386:x86-64)
ENTRY(_start)

SECTIONS
{
  . = 0;

  /* --- text: code, then everything read-only ------------------------------------------------ */
  .text : ALIGN(0x4000)
  {
    *(.text.unlikely .text.*_unlikely .text.unlikely.*)
    *(.text.exit .text.exit.*)
    *(.text.startup .text.startup.*)
    *(.text.hot .text.hot.*)
    *(.text .text.*)
  }
  .init : { KEEP(*(SORT_NONE(.init))) }
  .fini : { KEEP(*(SORT_NONE(.fini))) }
  /* libc++ finds its overridable functions between __start___lcxx_override and __stop___lcxx_override. */
  __lcxx_override : { KEEP(*(__lcxx_override)) }
  .plt : { *(.plt) *(.iplt) }

  .interp   : { *(.interp) }
  .dynsym   : { *(.dynsym) }
  .gnu.hash : { *(.gnu.hash) }
  .hash     : { *(.hash) }
  .dynstr   : { *(.dynstr) }
  .rela.dyn : { *(.rela.init) *(.rela.text .rela.text.*) *(.rela.rodata .rela.rodata.*) *(.rela.data .rela.data.*) *(.rela.got) *(.rela.bss .rela.bss.*) *(.rela.dyn) }
  .rela.plt : { *(.rela.plt) *(.rela.iplt) }

  .rodata : { *(.rodata .rodata.*) }
  /* libunwind is built without dl_iterate_phdr and finds unwind tables by these four symbols. */
  .eh_frame_hdr :
  {
    PROVIDE_HIDDEN(__eh_frame_hdr_start = .);
    *(.eh_frame_hdr)
    PROVIDE_HIDDEN(__eh_frame_hdr_end = .);
  }
  .eh_frame :
  {
    PROVIDE_HIDDEN(__eh_frame_start = .);
    KEEP(*(.eh_frame))
    PROVIDE_HIDDEN(__eh_frame_end = .);
  }
  .gcc_except_table : { *(.gcc_except_table .gcc_except_table.*) }

  /* --- RELRO: written by relocation, then read-only ----------------------------------------- */
  . = ALIGN(0x4000);
  /* First in the segment: the post-link step ends the text segment where .data.rel.ro begins
     (doc-9; tools/orbis-elf.py since ORB-26, create-fself before it). */
  .data.rel.ro : { *(.data.rel.ro.local .data.rel.ro.local.*) *(.data.rel.ro .data.rel.ro.*) }
  .preinit_array :
  {
    PROVIDE_HIDDEN(__preinit_array_start = .);
    KEEP(*(.preinit_array))
    PROVIDE_HIDDEN(__preinit_array_end = .);
  }
  /* Prioritised constructors first, in priority order, then the rest. A constructor declared with
   * init_priority(N) is in .init_array.N; libc++'s std::cout is one (doc-9). */
  .init_array :
  {
    PROVIDE_HIDDEN(__init_array_start = .);
    KEEP(*(SORT_BY_INIT_PRIORITY(.init_array.*) SORT_BY_INIT_PRIORITY(.ctors.*)))
    KEEP(*(.init_array .ctors))
    PROVIDE_HIDDEN(__init_array_end = .);
  }
  .fini_array :
  {
    PROVIDE_HIDDEN(__fini_array_start = .);
    KEEP(*(SORT_BY_INIT_PRIORITY(.fini_array.*) SORT_BY_INIT_PRIORITY(.dtors.*)))
    KEEP(*(.fini_array .dtors))
    PROVIDE_HIDDEN(__fini_array_end = .);
  }
  /* After PROGBITS sections, so the TLS segment's file offset stays congruent to its address. */
  /* The loader places the executable's static TLS block 32-byte aligned below the thread pointer;
   * lld's local-exec offsets agree only if PT_TLS is aligned the same (ORB-57, doc-19). */
  .tdata : ALIGN(32) { *(.tdata .tdata.*) }
  .tbss  : { *(.tbss .tbss.*) *(.tcommon) }
  .dynamic : { *(.dynamic) }
  /* Page-aligned for the same reason as .got.plt below: the two sit either side of the RELRO
     boundary the post-link step looks for, and a segment edge has to land on a 16 KiB page. */
  .got : ALIGN(0x4000) { *(.got) *(.igot) }

  /* --- read-write data ---------------------------------------------------------------------- */
  /* orbis-elf ends the RELRO segment after .got.plt and starts the data segment at
   * .data.sce_process_param, so both begin on a page (doc-9). */
  .got.plt : ALIGN(0x4000) { *(.got.plt) *(.igot.plt) }
  /* orbis-elf finds these by name: the process parameters of an executable, the module
   * parameters of a PRX. The names must survive into the output. An image has one of them, and it
   * begins the data segment on a page. */
  .data.sce_process_param : ALIGN(0x4000) { KEEP(*(.data.sce_process_param)) }
  .data.sce_module_param  : ALIGN(0x4000) { KEEP(*(.data.sce_module_param)) }
  .data : { *(.data .data.*) }
  .bss :
  {
    *(.dynbss)
    *(.bss .bss.*)
    *(COMMON)
  }
  _end = .;
  PROVIDE(end = .);
}
