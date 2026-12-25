// What the machine asks of whoever runs it: the page in a browser, or the program on a command line.
#pragma once
#include <cstddef>
#include <cstdint>

extern "C" {
/// Puts the 64 KiB of the part `part` that begin at `piece` * 64 KiB into `into`. Returns once they are there.
void host_piece(uint32_t part, uint32_t piece, uint8_t *into);
/// Milliseconds that only ever go forward.
double host_now(void);
/// Milliseconds since 1970.
double host_time(void);
/// The machine wrote these bytes to its serial port.
void host_said(const uint8_t *bytes, uint32_t size);
/// The machine sent this frame.
void host_frame(const uint8_t *bytes, uint32_t size);
/// Something happened to the connection the host opened from `port`: 1 it stands, 2 these bytes came, 3 it is over.
void host_stream(uint32_t port, uint32_t what, const uint8_t *bytes, uint32_t size);
/// Something the machine did that this board does not know, in words. It goes on.
void host_note(const char *words);
/// The machine cannot go on, in words.
[[noreturn]] void host_failed(const char *words);
/// Random bytes.
void host_random(uint8_t *into, uint32_t size);
}
