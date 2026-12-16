/* Timestamp independent kernel counter reads at each installed sampler read.
 * The sampler still receives its own unmodified read result. */
#define _GNU_SOURCE
#include <fcntl.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/syscall.h>
#include <time.h>
#include <unistd.h>

ssize_t read(int fd, void *buffer, size_t size) {
    char link[64];
    char path[PATH_MAX];
    const char *trace = getenv("NDU_TEST_CPU_TRACE");
    if (trace && snprintf(link, sizeof(link), "/proc/self/fd/%d", fd) > 0) {
        ssize_t length = readlink(link, path, sizeof(path) - 1);
        if (length > 0) {
            path[length] = '\0';
            if (size && strcmp(path, "/proc/stat") == 0 && lseek(fd, 0, SEEK_CUR) == 0) {
                int independent = open(path, O_RDONLY | O_CLOEXEC);
                if (independent >= 0) {
                    struct timespec now;
                    char counters[256];
                    clock_gettime(CLOCK_MONOTONIC, &now);
                    ssize_t count = syscall(SYS_read, independent, counters, sizeof(counters));
                    close(independent);
                    char *newline = count > 0 ? memchr(counters, '\n', count) : NULL;
                    if (newline) {
                        int out = open(trace, O_WRONLY | O_APPEND | O_CREAT | O_CLOEXEC, 0600);
                        if (out >= 0) {
                            dprintf(out, "%ld.%09ld %d %.*s\n", (long)now.tv_sec,
                                    now.tv_nsec, getpid(), (int)(newline - counters), counters);
                            close(out);
                        }
                    }
                }
            }
        }
    }
    return syscall(SYS_read, fd, buffer, size);
}
