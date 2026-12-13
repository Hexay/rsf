// LD_PRELOAD diagnostic: map the install's UnityPlayer.so (PT_LOADs, no init), relocate it, then hot-patch functions
// of the host executable (e.g. car-spike) to jump into Unity's own copies, to tell build differences from input ones.
// Build: cc -O1 -fPIC -shared -o out/unity-native/uexec.so tools/unity-native/uexec.c -ldl
// Env: UEXEC_LIB=<UnityPlayer.so>, UEXEC_PATCH="ours_hex=unity_hex,..." (link-time addresses: ours from `nm`, Unity's
// per build; research/vehicles/wheelcollider.md § Solver vs UnityPlayer). Unresolved imports trap with their name.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <elf.h>
#include <fcntl.h>
#include <link.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>

static uintptr_t exe_bias;
static int first_seen;

static int find_exe(struct dl_phdr_info* info, size_t size, void* data) {
    (void)size; (void)data;
    if (!first_seen) { exe_bias = info->dlpi_addr; first_seen = 1; }
    return 0;
}

#define MAXTRAP 4096
static const char* trap_names[MAXTRAP];
static int ntrap;

static void trap_hit(int i) {
    fprintf(stderr, "uexec: unresolved import called: %s\n", i < ntrap ? trap_names[i] : "?");
    abort();
}

// per-import stub: mov edi, i; movabs rax, trap_hit; jmp rax
static uint8_t* make_stubs(void) {
    uint8_t* p = mmap(NULL, MAXTRAP * 20, PROT_READ | PROT_WRITE | PROT_EXEC, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    for (int i = 0; i < MAXTRAP; i++) {
        uint8_t* s = p + i * 20;
        s[0] = 0xbf; memcpy(s + 1, &i, 4);
        s[5] = 0x48; s[6] = 0xb8; uint64_t f = (uint64_t)(uintptr_t)trap_hit; memcpy(s + 7, &f, 8);
        s[15] = 0xff; s[16] = 0xe0;
    }
    return p;
}

static uintptr_t load_unity(const char* path) {
    int fd = open(path, O_RDONLY);
    if (fd < 0) { perror("uexec open"); abort(); }
    struct stat st; fstat(fd, &st);
    uint8_t* f = mmap(NULL, st.st_size, PROT_READ, MAP_PRIVATE, fd, 0);
    Elf64_Ehdr* eh = (Elf64_Ehdr*)f;
    Elf64_Phdr* ph = (Elf64_Phdr*)(f + eh->e_phoff);
    uint64_t hi = 0;
    for (int i = 0; i < eh->e_phnum; i++)
        if (ph[i].p_type == PT_LOAD && ph[i].p_vaddr + ph[i].p_memsz > hi) hi = ph[i].p_vaddr + ph[i].p_memsz;
    uint8_t* base = mmap(NULL, hi + 0x1000, PROT_READ | PROT_WRITE | PROT_EXEC, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    for (int i = 0; i < eh->e_phnum; i++)
        if (ph[i].p_type == PT_LOAD) memcpy(base + ph[i].p_vaddr, f + ph[i].p_offset, ph[i].p_filesz);

    Elf64_Shdr* sh = (Elf64_Shdr*)(f + eh->e_shoff);
    Elf64_Sym* dynsym = NULL; const char* dynstr = NULL;
    for (int i = 0; i < eh->e_shnum; i++)
        if (sh[i].sh_type == SHT_DYNSYM) { dynsym = (Elf64_Sym*)(f + sh[i].sh_offset); dynstr = (const char*)(f + sh[sh[i].sh_link].sh_offset); }
    uint8_t* stubs = make_stubs();
    int nrel = 0, nbound = 0;
    for (int i = 0; i < eh->e_shnum; i++) {
        if (sh[i].sh_type != SHT_RELA) continue;
        Elf64_Rela* r = (Elf64_Rela*)(f + sh[i].sh_offset);
        size_t n = sh[i].sh_size / sizeof(Elf64_Rela);
        for (size_t k = 0; k < n; k++) {
            uint64_t* at = (uint64_t*)(base + r[k].r_offset);
            uint32_t type = ELF64_R_TYPE(r[k].r_info), si = ELF64_R_SYM(r[k].r_info);
            if (type == R_X86_64_RELATIVE) { *at = (uint64_t)(uintptr_t)base + r[k].r_addend; nrel++; continue; }
            if (type != R_X86_64_JUMP_SLOT && type != R_X86_64_GLOB_DAT && type != R_X86_64_64) continue;
            Elf64_Sym* s = &dynsym[si];
            const char* name = dynstr + s->st_name;
            if (s->st_shndx != SHN_UNDEF) { *at = (uint64_t)(uintptr_t)base + s->st_value + r[k].r_addend; continue; }
            void* sym = dlsym(RTLD_DEFAULT, name);
            if (sym) { *at = (uint64_t)(uintptr_t)sym + r[k].r_addend; nbound++; continue; }
            if (ntrap < MAXTRAP) { trap_names[ntrap] = name; *at = (uint64_t)(uintptr_t)(stubs + ntrap * 20); ntrap++; }
        }
    }
    // per-TU aos gMaskXYZ is dynamically initialised in Unity's build: run every such leaf initialiser
    static const uint8_t mask_init[] = {0xc7, 0x44, 0x24, 0xf4, 0xff, 0xff, 0xff, 0xff, 0x8b, 0x44, 0x24, 0xf4, 0x89, 0x05};
    int ninit = 0;
    for (int i = 0; i < eh->e_phnum; i++) {
        if (ph[i].p_type != PT_LOAD || !(ph[i].p_flags & PF_X)) continue;
        uint8_t* t = base + ph[i].p_vaddr;
        for (uint64_t k = 0; k + sizeof mask_init < ph[i].p_filesz; k++)
            if (t[k] == 0xc7 && !memcmp(t + k, mask_init, sizeof mask_init)) { ((void (*)(void))(t + k))(); ninit++; }
    }
    fprintf(stderr, "uexec: mapped %s at %p (%d relative, %d bound, %d trapped, %d mask inits)\n", path, (void*)base, nrel, nbound, ntrap, ninit);
    return (uintptr_t)base;
}

static void patch(uintptr_t at, uintptr_t to) {
    uintptr_t page = at & ~(uintptr_t)0xfff;
    mprotect((void*)page, 0x2000, PROT_READ | PROT_WRITE | PROT_EXEC);
    uint8_t* p = (uint8_t*)at;
    p[0] = 0x48; p[1] = 0xb8; memcpy(p + 2, &to, 8); p[10] = 0xff; p[11] = 0xe0;
    mprotect((void*)page, 0x2000, PROT_READ | PROT_EXEC);
}

__attribute__((constructor)) static void uexec_init(void) {
    const char* lib = getenv("UEXEC_LIB");
    const char* spec = getenv("UEXEC_PATCH");
    if (!lib || !spec || !*spec) return;
    dl_iterate_phdr(find_exe, NULL);
    uintptr_t ubase = load_unity(lib);
    char* s = strdup(spec);
    for (char* tok = strtok(s, ","); tok; tok = strtok(NULL, ",")) {
        uintptr_t ours = strtoull(tok, NULL, 16), theirs = strtoull(strchr(tok, '=') + 1, NULL, 16);
        patch(exe_bias + ours, ubase + theirs);
        fprintf(stderr, "uexec: %#lx -> unity %#lx\n", (unsigned long)ours, (unsigned long)theirs);
    }
    free(s);
}
