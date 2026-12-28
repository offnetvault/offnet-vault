// Small Windows-only bridge. No adapters are opened for rendering.
// Avoid collecting hardware identifiers, the machine name or account names.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <dxgi.h>
#include <cstdint>
#include <cstring>

struct Adapter {
    std::uint64_t dedicated;
    wchar_t name[128];
};
static_assert(sizeof(Adapter) == 264);

extern "C" int vault_pc(std::uint64_t *total, std::uint64_t *available,
                        Adapter *adapters, unsigned int capacity) noexcept {
    MEMORYSTATUSEX memory{};
    memory.dwLength = sizeof(memory);
    if (GlobalMemoryStatusEx(&memory)) {
        *total = memory.ullTotalPhys;
        *available = memory.ullAvailPhys;
    }
    IDXGIFactory1 *factory = nullptr;
    if (FAILED(CreateDXGIFactory1(__uuidof(IDXGIFactory1),
                                  reinterpret_cast<void **>(&factory)))) return -1;
    unsigned int count = 0;
    for (UINT i = 0; i < 64 && count < capacity; ++i) {
        IDXGIAdapter1 *adapter = nullptr;
        if (FAILED(factory->EnumAdapters1(i, &adapter))) break;
        DXGI_ADAPTER_DESC1 info{};
        HRESULT result = adapter->GetDesc1(&info);
        adapter->Release();
        if (FAILED(result) || (info.Flags & DXGI_ADAPTER_FLAG_SOFTWARE)) continue;
        auto &entry = adapters[count++];
        entry.dedicated = info.DedicatedVideoMemory;
        std::memcpy(entry.name, info.Description, sizeof(entry.name));
    }
    factory->Release();
    return static_cast<int>(count);
}
