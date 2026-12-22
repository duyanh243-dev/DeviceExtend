#ifndef AudioRing_h
#define AudioRing_h

#include <pthread.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    uint8_t *buf;
    size_t cap;
    size_t rd;
    size_t count;
    pthread_mutex_t lock;
} AudioRing;

static inline void AudioRingInit(AudioRing *r, size_t cap) {
    r->buf = (uint8_t *)malloc(cap);
    r->cap = cap;
    r->rd = 0;
    r->count = 0;
    pthread_mutex_init(&r->lock, NULL);
}

static inline void AudioRingFree(AudioRing *r) {
    free(r->buf);
    r->buf = NULL;
    pthread_mutex_destroy(&r->lock);
}

static inline size_t AudioRingCount(AudioRing *r) {
    pthread_mutex_lock(&r->lock);
    size_t n = r->count;
    pthread_mutex_unlock(&r->lock);
    return n;
}

static inline void AudioRingWrite(AudioRing *r, const uint8_t *d, size_t n) {
    pthread_mutex_lock(&r->lock);
    if (n > r->cap) { d += n - r->cap; n = r->cap; }
    if (r->count + n > r->cap) {
        size_t drop = r->count + n - r->cap;
        r->rd = (r->rd + drop) % r->cap;
        r->count -= drop;
    }
    size_t wr = (r->rd + r->count) % r->cap;
    size_t first = r->cap - wr < n ? r->cap - wr : n;
    memcpy(r->buf + wr, d, first);
    if (n > first) memcpy(r->buf, d + first, n - first);
    r->count += n;
    pthread_mutex_unlock(&r->lock);
}

static inline size_t AudioRingRead(AudioRing *r, uint8_t *dst, size_t n) {
    pthread_mutex_lock(&r->lock);
    if (n > r->count) n = r->count;
    size_t first = r->cap - r->rd < n ? r->cap - r->rd : n;
    memcpy(dst, r->buf + r->rd, first);
    if (n > first) memcpy(dst + first, r->buf, n - first);
    r->rd = (r->rd + n) % r->cap;
    r->count -= n;
    pthread_mutex_unlock(&r->lock);
    return n;
}

static inline size_t AudioRingTrim(AudioRing *r, size_t maxBytes, size_t keepBytes) {
    pthread_mutex_lock(&r->lock);
    size_t dropped = 0;
    if (r->count > maxBytes && r->count > keepBytes) {
        dropped = r->count - keepBytes;
        r->rd = (r->rd + dropped) % r->cap;
        r->count = keepBytes;
    }
    pthread_mutex_unlock(&r->lock);
    return dropped;
}

#endif
