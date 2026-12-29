#include "wifi.h"
#include "common/debug.h"

#include <string.h>
#include <ConnectivityKit/wifi/oh_wifi.h>

// Weak references keep fastfetch startable on OHOS versions older than these APIs.
__attribute__((weak)) Wifi_ResultCode OH_Wifi_IsWifiEnabled(bool* enabled);
__attribute__((weak)) Wifi_ResultCode OH_Wifi_GetLinkedInfo(OH_WifiLinkedInfo* info);

static const char* wifiStandardName(OH_WifiStandard standard) {
    switch (standard) {
        case OH_WIFI_STANDARD_11A: return "802.11a";
        case OH_WIFI_STANDARD_11B: return "802.11b";
        case OH_WIFI_STANDARD_11G: return "802.11g";
        case OH_WIFI_STANDARD_11N: return "802.11n (Wi-Fi 4)";
        case OH_WIFI_STANDARD_11AC: return "802.11ac (Wi-Fi 5)";
        case OH_WIFI_STANDARD_11AX: return "802.11ax (Wi-Fi 6)";
        case OH_WIFI_STANDARD_11AD: return "802.11ad (WiGig)";
        default: return nullptr;
    }
}

static uint16_t wifiChannelWidth(OH_WifiChannelWidth width) {
    switch (width) {
        case OH_WIFI_WIDTH_20MHZ: return 20;
        case OH_WIFI_WIDTH_40MHZ: return 40;
        case OH_WIFI_WIDTH_80MHZ: return 80;
        case OH_WIFI_WIDTH_160MHZ:
        case OH_WIFI_WIDTH_80MHZ_PLUS: return 160;
        default: return 0;
    }
}

const char* ffDetectWifi(FFlist* result) {
    bool enabledKnown = false;
    bool enabled = false;
    if (OH_Wifi_IsWifiEnabled) {
        Wifi_ResultCode rc = OH_Wifi_IsWifiEnabled(&enabled);
        if (rc == WIFI_SUCCESS) {
            enabledKnown = true;
        } else {
            FF_DEBUG("OH_Wifi_IsWifiEnabled() returned %d", (int) rc);
        }
    }

    bool linkedKnown = false;
    OH_WifiLinkedInfo info;
    memset(&info, 0, sizeof(info));
    if (OH_Wifi_GetLinkedInfo) {
        Wifi_ResultCode rc = OH_Wifi_GetLinkedInfo(&info);
        if (rc == WIFI_SUCCESS) {
            linkedKnown = true;
        } else {
            FF_DEBUG("OH_Wifi_GetLinkedInfo() returned %d", (int) rc);
        }
    }

    if (!enabledKnown && !linkedKnown) {
        return "OH_Wifi_IsWifiEnabled() and OH_Wifi_GetLinkedInfo() are unavailable or failed";
    }

    FFWifiResult* item = FF_LIST_ADD(FFWifiResult, *result);
    ffStrbufInitStatic(&item->inf.description, "Wi-Fi");
    ffStrbufInit(&item->inf.status);
    ffStrbufInit(&item->conn.status);
    ffStrbufInit(&item->conn.ssid);
    ffStrbufInit(&item->conn.bssid);
    ffStrbufInit(&item->conn.protocol);
    ffStrbufInit(&item->conn.security);
    item->conn.signalQuality = -DBL_MAX;
    item->conn.rxRate = -DBL_MAX;
    item->conn.txRate = -DBL_MAX;
    item->conn.channel = 0;
    item->conn.channelWidth = 0;
    item->conn.frequency = 0;

    if (enabledKnown) {
        ffStrbufSetStatic(&item->inf.status, enabled ? "Up" : "Down");
    }

    if (!linkedKnown) {
        // Permission denied or service error: keep the interface state only, without guessing a connection.
        return nullptr;
    }

    bool connected = info.connState == OH_WIFI_CONN_CONNECTED;
    ffStrbufSetStatic(&item->conn.status, connected ? "connected" : "disconnected");
    if (!connected) {
        return nullptr;
    }

    if (info.ssid[0]) ffStrbufSetS(&item->conn.ssid, info.ssid);
    if (info.bssid[0]) ffStrbufSetS(&item->conn.bssid, info.bssid);

    const char* protocol = wifiStandardName(info.wifiStandard);
    if (protocol) ffStrbufSetStatic(&item->conn.protocol, protocol);

    if (info.rssi >= -100 && info.rssi <= -50) {
        item->conn.signalQuality = (info.rssi + 100) * 2;
    } else if (info.rssi > -50 && info.rssi < 0) {
        item->conn.signalQuality = 100;
    }

    if (info.linkSpeed > 0) item->conn.txRate = (double) info.linkSpeed;
    if (info.rxLinkSpeed > 0) item->conn.rxRate = (double) info.rxLinkSpeed;
    item->conn.channelWidth = wifiChannelWidth(info.channelWidth);
    if (info.frequency > 0 && info.frequency < UINT16_MAX) {
        item->conn.frequency = (uint16_t) info.frequency;
        item->conn.channel = ffWifiFreqToChannel(item->conn.frequency);
    }

    FF_DEBUG("OHOS wifi: \"%s\" %s, rssi %d, freq %d, link %d/%d",
        info.ssid, item->conn.protocol.length ? item->conn.protocol.chars : "(no standard)",
        info.rssi, info.frequency, info.linkSpeed, info.rxLinkSpeed);
    return nullptr;
}
