#include "cpucache.h"

#include <libperfstat.h>
#include <sys/systemcfg.h>

const char* ffDetectCPUCache(FFCPUCacheResult* result) {
    uint32_t cores = 1;
    perfstat_partition_total_t partition;
    if (perfstat_partition_total(nullptr, &partition, sizeof(partition), 1) == 1 && partition.online_cpus > 0) {
        cores = (uint32_t) partition.online_cpus;
    } else if (_system_configuration.smt_threads > 0 && _system_configuration.ncpus > _system_configuration.smt_threads) {
        cores = (uint32_t) (_system_configuration.ncpus / _system_configuration.smt_threads);
    }

    // _system_configuration has the L1 caches and the size of the L2 cache, which is 0 when unknown.
    // It doesn't tell how the caches are shared, so all of them are counted once per core.
    // For L2 this assumes a private cache per core, which holds for POWER7 and later
    if (_system_configuration.dcache_size > 0) {
        ffCPUCacheAddItem(result, 1, (uint32_t) _system_configuration.dcache_size, (uint32_t) _system_configuration.dcache_line, FF_CPU_CACHE_TYPE_DATA)->num = cores;
    }
    if (_system_configuration.icache_size > 0) {
        ffCPUCacheAddItem(result, 1, (uint32_t) _system_configuration.icache_size, (uint32_t) _system_configuration.icache_line, FF_CPU_CACHE_TYPE_INSTRUCTION)->num = cores;
    }
    if (_system_configuration.L2_cache_size > 0) {
        ffCPUCacheAddItem(result, 2, (uint32_t) _system_configuration.L2_cache_size, 0, FF_CPU_CACHE_TYPE_UNIFIED)->num = cores;
    }

    if (result->caches[0].length == 0 && result->caches[1].length == 0) {
        return "No CPU cache information in _system_configuration";
    }

    return nullptr;
}
