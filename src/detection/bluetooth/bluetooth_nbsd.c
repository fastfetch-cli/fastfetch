#include "bluetooth.h"
#include "common/debug.h"
#include "common/percent.h"

#include <sys/endian.h>

#include <bluetooth.h>
#include <netbt/bluetooth.h>
#include <netbt/hci.h>

#include <errno.h>
#include <float.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#define HCI_DISCOVERY_TIMEOUT 10
#define HCI_INQUIRY_TIMEOUT 5
#define HCI_REMOTE_NAME_TIMEOUT 3
#define HCI_MAX_RESPONSES 255

struct BluetoothContext {
    FFlist* devices;
    struct timespec deadline;
    bool inquiryAttempted;
    bool inquirySucceeded;
};

static time_t getRemainingTimeout(const struct timespec* deadline)
{
    struct timespec now;

    if (clock_gettime(CLOCK_MONOTONIC, &now) != 0)
        return 0;

    time_t remaining = deadline->tv_sec - now.tv_sec;

    // Round down to avoid exceeding the remaining timeout.
    if (deadline->tv_nsec < now.tv_nsec)
        --remaining;

    return remaining > 0 ? remaining : 0;
}

static const char* getDeviceType(const uint8_t devClass[3])
{
    // Class of Device (CoD) major device class.
    switch (devClass[1] & 0x1F) {
        case 0x01: return "Computer";
        case 0x02: return "Phone";
        case 0x03: return "LAN";
        case 0x04: return "Audio/Video";
        case 0x05: return "Peripheral";
        case 0x06: return "Imaging";
        case 0x07: return "Wearable";
        case 0x08: return "Toy";
        case 0x09: return "Health";
        default:   return "Miscellaneous";
    }
}

static void getRemoteName(
    int sockfd,
    const struct bt_devinquiry* req,
    char* name,
    size_t nameSize,
    time_t timeout
) {
    if (timeout <= 0 || nameSize == 0)
        return;

    hci_remote_name_req_cp cp = {0};
    hci_remote_name_req_compl_ep rp = {0};

    // Inquiry results contain the paging parameters needed for the name request.
    bdaddr_copy(&cp.bdaddr, &req->bdaddr);
    cp.page_scan_rep_mode = req->pscan_rep_mode;
    cp.clock_offset = htole16(req->clock_offset);

    struct bt_devreq devreq = {
        .opcode = HCI_CMD_REMOTE_NAME_REQ,
        .event = HCI_EVENT_REMOTE_NAME_REQ_COMPL,
        .cparam = &cp,
        .clen = sizeof(cp),
        .rparam = &rp,
        .rlen = sizeof(rp),
    };

    if (bt_devreq(sockfd, &devreq, timeout) < 0) {
        FF_DEBUG("Remote name request failed: %s (%d)", strerror(errno), errno);
        return;
    }

    if (devreq.rlen < sizeof(rp)) {
        FF_DEBUG("Remote name request returned an incomplete response");
        return;
    }

    if (rp.status != 0) {
        FF_DEBUG("Remote name request returned status: 0x%02x", rp.status);
        return;
    }

    rp.name[sizeof(rp.name) - 1] = '\0';
    strlcpy(name, rp.name, nameSize);
}

static void addDevice(
    int sockfd,
    const struct bt_devinquiry* req,
    struct BluetoothContext* context
) {
    FFBluetoothResult* device = FF_LIST_ADD(FFBluetoothResult, *context->devices);

    char name[HCI_UNIT_NAME_SIZE] = {0};

    // Keep all requests within the discovery timeout.
    time_t timeout = getRemainingTimeout(&context->deadline);

    if (timeout > HCI_REMOTE_NAME_TIMEOUT)
        timeout = HCI_REMOTE_NAME_TIMEOUT;

    getRemoteName(sockfd, req, name, sizeof(name), timeout);

    // Fall back to "Unknown Device" upon Remote Name request failure.
    ffStrbufInitS(&device->name, name[0] ? name : "Unknown Device");

    ffStrbufInitS(&device->address, bt_ntoa(&req->bdaddr, NULL));
    ffStrbufUpperCase(&device->address);
    ffStrbufInitS(&device->type, getDeviceType(req->dev_class));

    device->deviceType = FF_BLUETOOTH_DEVICE_TYPE_CLASSIC_BIT;
    device->battery = 0;

    // Use RSSI when available.
    device->signalQuality = req->rssi != 0
        ? ffRssiToSignalQuality(req->rssi)
        : -DBL_MAX;

    // NetBSD's Bluetooth API does not expose connection state.
    // Match the existing BSD backend behavior.
    device->connected = true;
}

// Standard inquiry results don't include RSSI, so enable RSSI mode temporarily.
// If RSSI mode was already enabled on the given interface, leave it untouched.
static bool getInquiryMode(int sockfd, uint8_t* mode)
{
    hci_read_inquiry_mode_rp rp = {0};

    struct bt_devreq req = {
        .opcode = HCI_CMD_READ_INQUIRY_MODE,
        .event = 0,
        .rparam = &rp,
        .rlen = sizeof(rp),
    };

    if (bt_devreq(sockfd, &req, 1) < 0 || rp.status != 0)
        return false;

    *mode = rp.mode;
    return true;
}

static bool setInquiryMode(int sockfd, uint8_t mode)
{
    hci_write_inquiry_mode_cp cp = {.mode = mode};
    hci_write_inquiry_mode_rp rp = {0};

    struct bt_devreq req = {
        .opcode = HCI_CMD_WRITE_INQUIRY_MODE,
        .event = 0,
        .cparam = &cp,
        .clen = sizeof(cp),
        .rparam = &rp,
        .rlen = sizeof(rp),
    };

    return bt_devreq(sockfd, &req, 1) >= 0 && rp.status == 0;
}


static int discoverDevices(
    int sockfd,
    const struct bt_devinfo* info,
    void* userdata
) {
    struct BluetoothContext* context = userdata;

    // Skip disabled controllers.
    if (!info->enabled)
        return 0;

    time_t timeout = getRemainingTimeout(&context->deadline);

    if (timeout == 0)
        return 0;

    if (timeout > HCI_INQUIRY_TIMEOUT)
        timeout = HCI_INQUIRY_TIMEOUT;

    context->inquiryAttempted = true;
    
    // Enable RSSI inquiry mode when supported.
    uint8_t originalInquiryMode;
    bool restoreInquiryMode = false;

    // NOTE: Changing the inquiry mode requires root privileges;
    //       continue without RSSI otherwise.
    if (getInquiryMode(sockfd, &originalInquiryMode) &&
        originalInquiryMode != 1) {
        restoreInquiryMode = setInquiryMode(sockfd, 1);
    }

    struct bt_devinquiry* results = NULL;

    timeout = getRemainingTimeout(&context->deadline);

    if (timeout > HCI_INQUIRY_TIMEOUT)
        timeout = HCI_INQUIRY_TIMEOUT;

    int count = timeout > 0
        ? bt_devinquiry(
            info->devname,
            timeout,
            HCI_MAX_RESPONSES,
            &results
        )
        : 0;

    // Restore the original inquiry mode.
    if (restoreInquiryMode &&
        !setInquiryMode(sockfd, originalInquiryMode)) {
        FF_DEBUG("Failed to restore Bluetooth inquiry mode on %s",
            info->devname);
    }

    if (count < 0) {
        FF_DEBUG("Bluetooth inquiry failed on %s: %s (%d)",
            info->devname, strerror(errno), errno);
        free(results);
        return 0;
    }

    context->inquirySucceeded = true;

    for (int i = 0; i < count; ++i)
        addDevice(sockfd, &results[i], context);

    // bt_devinquiry() allocates the result array.
    free(results);

    // Continue with the next controller.
    return 0;
}

const char* ffDetectBluetooth(
    FFBluetoothOptions* options,
    FFlist* devices /* FFBluetoothResult */
) {
    if (!(options->showType & FF_BLUETOOTH_DEVICE_TYPE_CLASSIC_BIT))
        return NULL;

    struct BluetoothContext context = {
        .devices = devices,
        .inquiryAttempted = false,
        .inquirySucceeded = false,
    };

    // Use a monotonic clock so system time adjustments do not affect the timeout.
    if (clock_gettime(CLOCK_MONOTONIC, &context.deadline) != 0)
        return "Unable to initialize Bluetooth discovery timeout";

    context.deadline.tv_sec += HCI_DISCOVERY_
TIMEOUT;

    if (bt_devenum(discoverDevices, &context) < 0) {
        FF_DEBUG("bt_devenum() failed: %s (%d)", strerror(errno), errno);
        return "Bluetooth controller enumeration failed";
    }

    if (context.inquiryAttempted && !context.inquirySucceeded)
        return "Bluetooth inquiry failed";

    return NULL;
}
