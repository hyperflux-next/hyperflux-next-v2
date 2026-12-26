// SPDX-License-Identifier: GPL-2.0-only

#pragma once

#include <nlohmann/json.hpp>

#include <atomic>
#include <map>
#include <memory>
#include <mutex>
#include <string>

class OpenRGBPluginAPIInterface;
class RGBController;
class RGBControllerInterface;

namespace hyperflux::openrgb
{

// A serial number without the blanks RazerController pads it with. Empty when
// the device gave none.
[[nodiscard]] std::string trimmed(const std::string& serial);

// Shows one of the plugin's own controllers in OpenRGB.
//
// Plugin API 5 hosts only list controllers they created, so the host makes
// a virtual controller from the local one's description and the mirror
// forwards every change made to it back to the local controller, which
// does the device I/O. LED and mode changes arrive through the host
// controller's update callback, on the thread that made them: OpenRGB 1.0
// and 1.1 keep only CONTROLLER_FLAG_VIRTUAL from a virtual controller's
// flags, so the host's device thread would drop a request that arrives
// while it runs a hook. Zone modes and saving go through their hooks.
//
// Create and destroy mirrors on the GUI thread: registering refreshes
// OpenRGB's device list there and blocks other registering threads until
// the refresh is done.
class Mirror
{
public:
    // Null when the host refuses the description. `state` is what state()
    // gave for the device before, or null.
    [[nodiscard]] static std::unique_ptr<Mirror> create(OpenRGBPluginAPIInterface& api, RGBController& local,
                                                        const nlohmann::json& state);
    Mirror(const Mirror&) = delete;
    Mirror& operator=(const Mirror&) = delete;
    ~Mirror();

    // Takes the host controller out of OpenRGB without deleting it, and lets
    // go of the local one. See MirrorSet::begin_unload.
    void retire() noexcept;

    // The mode and colours OpenRGB last set. Null when it has set none.
    [[nodiscard]] nlohmann::json state() const;

private:
    Mirror(OpenRGBPluginAPIInterface& api, RGBController& local) noexcept;

    static void host_updated(void* mirror, unsigned int reason, void* controller) noexcept;
    static void update_zone_mode(void* mirror, int zone) noexcept;
    static void save_mode(void* mirror) noexcept;
    void restore(const nlohmann::json& state);
    bool copy_colours() noexcept;
    void copy_mode() noexcept;
    void copy_zone_mode(unsigned int zone) noexcept;

    OpenRGBPluginAPIInterface* api_;
    // OpenRGB calls the zone mode and save hooks without a lock that anyone
    // could wait for, so a late one may still come after retire().
    std::mutex hooks_;
    RGBController* local_; // null once retired
    // Set before OpenRGB can call back, and never changed after that.
    RGBControllerInterface* host_ = nullptr;
    bool registered_ = false;
    // Set once a frame with colour in it has arrived. OpenRGB hands every
    // new controller an all-black buffer first, which would blank the
    // device as soon as it shows up.
    std::atomic<bool> lit_ {false};
    // Set once a mode or a frame has gone to the device.
    std::atomic<bool> used_ {false};
};

// Everything but save() and load() belongs to the GUI thread. OpenRGB also
// saves and loads profiles on its server's threads.
class MirrorSet
{
public:
    explicit MirrorSet(OpenRGBPluginAPIInterface& api) noexcept;
    ~MirrorSet() { clear(); }

    void add(RGBController& local);
    void remove(RGBController& local) noexcept;
    void clear() noexcept;

    // OpenRGB applies a profile to the devices it lists at that moment. Ours
    // come later (after sleep, a replug, and always at start), as new
    // controllers with nothing set. So the set remembers each device's state
    // by serial number, takes more from a profile, and gives a device its
    // state when it is added.
    [[nodiscard]] nlohmann::json save();
    void load(const nlohmann::json& states);

    // On exit OpenRGB stops following its device list before it unloads
    // plugins. Its device pages still hold our host controllers and use
    // them while they are destroyed, after Unload has returned. From here
    // on, removing a mirror retires its host controller and leaves it for
    // the next MirrorSet to delete. OpenRGB makes that one, with the next
    // Load, only when it isn't exiting.
    void begin_unload() noexcept { unloading_ = true; }

    [[nodiscard]] OpenRGBPluginAPIInterface& api() const noexcept { return *api_; }

private:
    void remember(RGBController& local, const Mirror& mirror);

    OpenRGBPluginAPIInterface* api_;
    std::mutex mutex_; // mirrors_, for changing it, and states_
    std::map<RGBController*, std::unique_ptr<Mirror>> mirrors_;
    nlohmann::json states_;
    bool unloading_ = false;
};

} // namespace hyperflux::openrgb
