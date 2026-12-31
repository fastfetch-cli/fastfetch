#pragma once

#include "fastfetch.h"

#ifdef FF_HAVE_THREADS
    #if defined(_WIN32)
        #include "common/windows/nt.h"
        #include <synchapi.h>
        #include <process.h>
        #include <processthreadsapi.h>
        #define FF_THREAD_MUTEX_INITIALIZER SRWLOCK_INIT
typedef SRWLOCK FFThreadMutex;
typedef HANDLE FFThreadType;
[[gnu::nonnull(1)]] static inline void ffThreadMutexLock(FFThreadMutex* mutex) {
    AcquireSRWLockExclusive(mutex);
}
[[gnu::nonnull(1)]] static inline void ffThreadMutexUnlock(FFThreadMutex* mutex) {
    ReleaseSRWLockExclusive(mutex);
}
// `data` is the thread argument and may be null; `func` may not
[[gnu::nonnull(1)]] static inline FFThreadType ffThreadCreate(unsigned(__stdcall* func)(void*), void* data) {
    return (FFThreadType) _beginthreadex(nullptr, 0, func, data, 0, nullptr);
}
        #define FF_THREAD_ENTRY_DECL_WRAPPER(fn, paramType)        \
            static __stdcall unsigned fn##ThreadMain(void* data) { \
                fn((paramType) data);                              \
                return 0;                                          \
            }
        #define FF_THREAD_ENTRY_DECL_WRAPPER_NOPARAM(fn) \
            static __stdcall unsigned fn##ThreadMain() { \
                fn();                                    \
                return 0;                                \
            }
static inline void ffThreadDetach(FFThreadType thread) {
    NtClose(thread);
}
static inline void ffThreadJoin(FFThreadType thread) {
    NtWaitForSingleObject(thread, FALSE, nullptr);
    NtClose(thread);
}
static inline uintptr_t ffThreadGetCurrentId() {
    return (uintptr_t) ffGetTeb()->ClientId.UniqueThread;
}
    #else
        #include <pthread.h>
        #if FF_HAVE_PTHREAD_NP
            #include <pthread_np.h>
        #endif
typedef pthread_t FFThreadType;
        #if __APPLE__
            #include <os/lock.h>
            #define FF_THREAD_MUTEX_INITIALIZER OS_UNFAIR_LOCK_INIT
typedef os_unfair_lock FFThreadMutex;
[[gnu::nonnull(1)]] static inline void ffThreadMutexLock(os_unfair_lock* mutex) {
    os_unfair_lock_lock(mutex);
}
[[gnu::nonnull(1)]] static inline void ffThreadMutexUnlock(os_unfair_lock* mutex) {
    os_unfair_lock_unlock(mutex);
}
        #else
            #define FF_THREAD_MUTEX_INITIALIZER PTHREAD_MUTEX_INITIALIZER
typedef pthread_mutex_t FFThreadMutex;
[[gnu::nonnull(1)]] static inline void ffThreadMutexLock(FFThreadMutex* mutex) {
    pthread_mutex_lock(mutex);
}
[[gnu::nonnull(1)]] static inline void ffThreadMutexUnlock(FFThreadMutex* mutex) {
    pthread_mutex_unlock(mutex);
}
        #endif
// `data` is the thread argument and may be null; `func` may not
[[gnu::nonnull(1)]] static inline FFThreadType ffThreadCreate(void* (*func)(void*), void* data) {
    FFThreadType newThread = 0;
    pthread_create(&newThread, nullptr, func, data);
    return newThread;
}
        #define FF_THREAD_ENTRY_DECL_WRAPPER(fn, paramType) \
            static void* fn##ThreadMain(void* data) {       \
                fn((paramType) data);                       \
                return nullptr;                                \
            }
        #define FF_THREAD_ENTRY_DECL_WRAPPER_NOPARAM(fn) \
            static void* fn##ThreadMain() {              \
                fn();                                    \
                return nullptr;                             \
            }
static inline void ffThreadDetach(FFThreadType thread) {
    pthread_detach(thread);
}
static inline void ffThreadJoin(FFThreadType thread) {
    pthread_join(thread, nullptr);
}
static inline uintptr_t ffThreadGetCurrentId() {
    return (uintptr_t) pthread_self();
}
    #endif
#else // FF_HAVE_THREADS
    #define FF_THREAD_MUTEX_INITIALIZER 0
typedef char FFThreadMutex;
// The stubs deliberately ignore their argument, so no `nonnull` here
static inline void ffThreadMutexLock([[maybe_unused]] FFThreadMutex* mutex) {}
static inline void ffThreadMutexUnlock([[maybe_unused]] FFThreadMutex* mutex) {}
    #define FF_THREAD_ENTRY_DECL_WRAPPER(fn, paramType)
#endif // FF_HAVE_THREADS
