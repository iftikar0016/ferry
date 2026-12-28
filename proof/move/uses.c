// Runs in a machine from before a move until after it, and uses all that its processor was shown to have, again and again. What
// comes out has to be what came out the first time, and vector registers have to hold what was put into them however long the
// machine was held still meanwhile. What the new processor cannot do ends in SIGILL, and that is said as well.
//   uses FILE        writes one line to FILE every time: how often all was used, what is used, and what went wrong
//   gcc -O1 -static -o uses uses.c
#include <cpuid.h>
#include <immintrin.h>
#include <setjmp.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

typedef uint8_t bytes[256] __attribute__((aligned(64)));
static bytes in, out;
static sigjmp_buf back;
static void ill(int signal) { (void)signal; siglongjmp(back, 1); }

#define USES(name, with) __attribute__((target(with), noinline)) static void name(void)
#define X(at) _mm_load_si128((void *)(in + at))
#define Y(at) _mm256_load_si256((void *)(in + at))
#define Z(at) _mm512_load_si512(in + at)
USES(use_sse42, "sse4.2") { *(uint64_t *)out = _mm_crc32_u64(7, *(uint64_t *)in); }
USES(use_popcnt, "popcnt") { *(uint64_t *)out = _mm_popcnt_u64(*(uint64_t *)in); }
USES(use_aes, "aes") { _mm_store_si128((void *)out, _mm_aesenc_si128(X(0), X(16))); }
USES(use_pclmul, "pclmul") { _mm_store_si128((void *)out, _mm_clmulepi64_si128(X(0), X(16), 1)); }
USES(use_avx, "avx") { _mm256_store_ps((void *)out, _mm256_cvtepi32_ps(Y(0))); }
USES(use_fma, "fma") { __m256 a = _mm256_cvtepi32_ps(Y(0)); _mm256_store_ps((void *)out, _mm256_fmadd_ps(a, a, a)); }
USES(use_f16c, "f16c") { _mm256_store_ps((void *)out, _mm256_cvtph_ps(_mm_and_si128(X(0), _mm_set1_epi16(0x3fff)))); }
USES(use_avx2, "avx2") { _mm256_store_si256((void *)out, _mm256_mullo_epi32(Y(0), Y(32))); }
USES(use_bmi1, "bmi") { *(uint64_t *)out = _tzcnt_u64(*(uint64_t *)in) + _andn_u64(*(uint64_t *)in, *(uint64_t *)(in + 8)); }
USES(use_bmi2, "bmi2") { *(uint64_t *)out = _pdep_u64(*(uint64_t *)in, *(uint64_t *)(in + 8)) ^ _pext_u64(*(uint64_t *)(in + 16), *(uint64_t *)in); }
USES(use_lzcnt, "lzcnt") { *(uint64_t *)out = _lzcnt_u64(*(uint64_t *)in >> 9); }
static void use_movbe(void) { __asm__ volatile("movbe %1, %%rax\n mov %%rax, %0" : "=m"(*(uint64_t *)out) : "m"(*(uint64_t *)in) : "rax"); }
USES(use_adx, "adx") { unsigned long long sum; out[8] = _addcarryx_u64(1, *(uint64_t *)in, *(uint64_t *)(in + 8), &sum); memcpy(out, &sum, 8); }
USES(use_sha, "sha,sse4.1") { _mm_store_si128((void *)out, _mm_sha256rnds2_epu32(X(0), X(16), X(32))); }
USES(use_rdrand, "rdrnd") { unsigned long long any; int n = 0; while (!_rdrand64_step(&any) && n < 1000) n++; out[0] = n < 1000; }
USES(use_rdseed, "rdseed") { unsigned long long any; int n = 0; while (!_rdseed64_step(&any) && n < 100000) n++; out[0] = n < 100000; }
USES(use_clflushopt, "clflushopt") { _mm_clflushopt(in + 128); }
USES(use_clwb, "clwb") { _mm_clwb(in + 128); }
USES(use_fsgsbase, "fsgsbase") { out[0] = _readfsbase_u64() != 0; }
USES(use_rdpid, "rdpid") { (void)_rdpid_u32(); }
USES(use_xsavec, "xsavec") { static uint8_t area[4096] __attribute__((aligned(64))); _xsavec64(area, 3); }
USES(use_gfni, "gfni,sse4.1") { _mm_store_si128((void *)out, _mm_gf2p8mul_epi8(X(0), X(16))); }
USES(use_vaes, "vaes,avx2") { _mm256_store_si256((void *)out, _mm256_aesenc_epi128(Y(0), Y(32))); }
USES(use_vpclmul, "vpclmulqdq,avx2") { _mm256_store_si256((void *)out, _mm256_clmulepi64_epi128(Y(0), Y(32), 1)); }
USES(use_512f, "avx512f") { _mm512_store_si512(out, _mm512_mullo_epi32(Z(0), Z(64))); }
USES(use_512dq, "avx512dq") { _mm512_store_si512(out, _mm512_mullo_epi64(Z(0), Z(64))); }
USES(use_512bw, "avx512bw") { _mm512_store_si512(out, _mm512_mullo_epi16(Z(0), Z(64))); }
USES(use_512vl, "avx512vl") { _mm256_store_si256((void *)out, _mm256_rolv_epi32(Y(0), Y(32))); }
USES(use_512cd, "avx512cd") { _mm512_store_si512(out, _mm512_conflict_epi32(Z(0))); }
USES(use_512ifma, "avx512ifma") { _mm512_store_si512(out, _mm512_madd52lo_epu64(Z(0), Z(64), Z(128))); }
USES(use_512vbmi, "avx512vbmi") { _mm512_store_si512(out, _mm512_permutexvar_epi8(Z(0), Z(64))); }
USES(use_512vbmi2, "avx512vbmi2") { _mm512_store_si512(out, _mm512_shldv_epi32(Z(0), Z(64), Z(128))); }
USES(use_512vnni, "avx512vnni") { _mm512_store_si512(out, _mm512_dpbusd_epi32(Z(0), Z(64), Z(128))); }
USES(use_512bitalg, "avx512bitalg") { _mm512_store_si512(out, _mm512_popcnt_epi8(Z(0))); }
USES(use_512popcnt, "avx512vpopcntdq") { _mm512_store_si512(out, _mm512_popcnt_epi64(Z(0))); }
USES(use_512bf16, "avx512bf16") { _mm256_store_si256((void *)out, (__m256i)_mm512_cvtneps_pbh(_mm512_cvtepi32_ps(Z(0)))); }
USES(use_512fp16, "avx512fp16") { _mm512_store_ph(out, _mm512_cvtepi16_ph(Z(0))); }
USES(use_avxvnni, "avxvnni") { _mm256_store_si256((void *)out, _mm256_dpbusd_avx_epi32(Y(0), Y(32), Y(64))); }
USES(use_serialize, "serialize") { _serialize(); }

// Holds a number in every vector register for about 20 ms, in which the machine may be moved.
#define HOLDS(name, kind, all) __attribute__((noinline)) static void name(void) { uint64_t was[8] __attribute__((aligned(64))), is[8] __attribute__((aligned(64))); int wrong = 0; \
	for (int i = 0; i < 8; i++) was[i] = 0x0123456789abcdefull * (i + 3); \
	__asm__ volatile("vmovdqu" kind " %1, %%" all "7\n vmovdqu" kind " %1, %%" all "15\n rdtsc\n mov %%eax, %%esi\n 1: pause\n rdtsc\n sub %%esi, %%eax\n cmp $50000000, %%eax\n jb 1b\n" \
		"vmovdqu" kind " %%" all "15, %0" : "=m"(is) : "m"(was) : "eax", "edx", "esi", "xmm7", "xmm15", "cc"); \
	wrong = memcmp(was, is, all[0] == 'z' ? 64 : 32); out[0] = wrong != 0; out[1] = 1; }
HOLDS(use_hold256, "", "ymm") HOLDS(use_hold512, "64", "zmm")

#define F(name, leaf, index, reg, bit) { #name, use_##name, leaf, index, reg, bit }
enum { A, B, C, D };
static const struct { const char *name; void (*use)(void); unsigned leaf, index, reg, bit; } all[] = {
	F(sse42, 1, 0, C, 20), F(popcnt, 1, 0, C, 23), F(aes, 1, 0, C, 25), F(pclmul, 1, 0, C, 1), F(avx, 1, 0, C, 28), F(fma, 1, 0, C, 12),
	F(f16c, 1, 0, C, 29), F(movbe, 1, 0, C, 22), F(rdrand, 1, 0, C, 30), F(avx2, 7, 0, B, 5), F(bmi1, 7, 0, B, 3), F(bmi2, 7, 0, B, 8),
	F(adx, 7, 0, B, 19), F(sha, 7, 0, B, 29), F(rdseed, 7, 0, B, 18), F(clflushopt, 7, 0, B, 23), F(clwb, 7, 0, B, 24), F(fsgsbase, 7, 0, B, 0),
	F(512f, 7, 0, B, 16), F(512dq, 7, 0, B, 17), F(512ifma, 7, 0, B, 21), F(512cd, 7, 0, B, 28), F(512bw, 7, 0, B, 30), F(512vl, 7, 0, B, 31),
	F(512vbmi, 7, 0, C, 1), F(512vbmi2, 7, 0, C, 6), F(gfni, 7, 0, C, 8), F(vaes, 7, 0, C, 9), F(vpclmul, 7, 0, C, 10), F(512vnni, 7, 0, C, 11),
	F(512bitalg, 7, 0, C, 12), F(512popcnt, 7, 0, C, 14), F(rdpid, 7, 0, C, 22), F(serialize, 7, 0, D, 14), F(512fp16, 7, 0, D, 23),
	F(avxvnni, 7, 1, A, 4), F(512bf16, 7, 1, A, 5), F(xsavec, 0xd, 1, A, 1), F(lzcnt, 0x80000001, 0, C, 5),
	F(hold256, 7, 0, B, 5), F(hold512, 7, 0, B, 16) };
enum { COUNT = sizeof all / sizeof *all };

static void ask(unsigned leaf, unsigned index, unsigned r[4]) { __cpuid_count(leaf, index, r[0], r[1], r[2], r[3]); }
// What the processor says it can do. It must never change under a running machine.
static void says(unsigned into[6][4])
{
	static const unsigned of[6][2] = { { 1, 0 }, { 7, 0 }, { 7, 1 }, { 0xd, 1 }, { 0x80000001, 0 }, { 0x80000008, 0 } };
	for (int i = 0; i < 6; i++) ask(of[i][0], of[i][1], into[i]);
	into[0][1] = into[3][1] = 0; // on which processor this ran, and a size that follows what is switched on
}

int main(int count, char **words)
{
	static bytes first[COUNT];
	static unsigned was[6][4], is[6][4];
	unsigned r[4];
	char used[600] = "", wrong[600] = "";
	int has[COUNT], n = 0;

	if (count != 2) return 2;
	signal(SIGILL, ill);
	for (int i = 0; i < 256; i++) in[i] = i * 167 + 13;
	says(was);
	for (int i = 0; i < COUNT; i++) {
		ask(all[i].leaf, all[i].index, r);
		has[i] = r[all[i].reg] >> all[i].bit & 1;
		n += has[i];
	}
	for (unsigned long round = 0;; round++) {
		for (int i = 0; i < COUNT; i++) {
			if (!has[i]) continue;
			memset(out, 0, sizeof out);
			if (sigsetjmp(back, 1)) {
				// One that never worked, because the kernel in here did not switch it on, says nothing about a move.
				if (!round) { has[i] = 0; n--; continue; }
				snprintf(wrong + strlen(wrong), sizeof wrong - strlen(wrong), " %s is not there;", all[i].name);
				has[i] = 0;
				continue;
			}
			all[i].use();
			if (!round) { memcpy(first[i], out, sizeof out); strcat(strcat(used, " "), all[i].name); }
			else if (memcmp(first[i], out, sizeof out)) { snprintf(wrong + strlen(wrong), sizeof wrong - strlen(wrong), " %s is wrong;", all[i].name); has[i] = 0; }
		}
		says(is);
		if (memcmp(was, is, sizeof is)) { snprintf(wrong + strlen(wrong), sizeof wrong - strlen(wrong), " it says it is another;"); memcpy(was, is, sizeof is); }
		char making[256];
		snprintf(making, sizeof making, "%s.new", words[1]);
		FILE *file = fopen(making, "w");
		if (file) { fprintf(file, "used %lu times, %d kinds:%s | wrong:%s\n", round + 1, n, used, *wrong ? wrong : " nothing"); fclose(file); rename(making, words[1]); }
		usleep(20000);
	}
}
