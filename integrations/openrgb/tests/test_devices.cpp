// SPDX-License-Identifier: GPL-2.0-only
//
// The devices as OpenRGB gets to see them: mirrors in a stand-in for the
// host, which makes OpenRGB's own virtual controllers, and discovery
// following a scripted bridge.

#include "check.hpp"

#include "discovery.hpp"
#include "fake_bridge.hpp"
#include "mirror.hpp"

#include "OpenRGBPluginInterface.h"
#include "RGBController_Virtual.h"

#include <sys/un.h>

#include <atomic>
#include <filesystem>
#include <fstream>
#include <thread>

using namespace hyperflux;
using namespace hyperflux::openrgb;
using namespace std::chrono_literals;

namespace
{

constexpr RGBColor red = ToRGBColor(255, 0, 0);

template<typename Condition>
bool soon(Condition condition)
{
    for(int i = 0; i < 400 && !condition(); ++i)
        std::this_thread::sleep_for(5ms);
    return condition();
}

// A device with four LEDs that takes 2 ms for a frame.
class Lamp final : public RGBController
{
public:
    using Colours = std::vector<RGBColor>;

    explicit Lamp(const std::string& serial_number, std::atomic<int>* frames = nullptr) : frames_(frames)
    {
        serial = serial_number + "   ";
        type = DEVICE_TYPE_MOUSE;
        modes.resize(2);
        modes[0].name = "Direct";
        modes[0].color_mode = MODE_COLORS_PER_LED;
        modes[1].name = "Static";
        modes[1].color_mode = MODE_COLORS_MODE_SPECIFIC;
        modes[1].colors_min = modes[1].colors_max = 1;
        modes[1].colors.resize(1);
        zones.resize(1);
        zones[0].leds_count = zones[0].leds_min = zones[0].leds_max = 4;
        leds.resize(4);
        SetupColors();
    }
    ~Lamp() override { Shutdown(); }

    // The last frame, the one colour of Static, or nothing yet.
    Colours shown()
    {
        std::lock_guard lock(mutex_);
        return shown_;
    }

private:
    void DeviceUpdateLEDs() override
    {
        std::this_thread::sleep_for(2ms);
        if(frames_ != nullptr)
            ++*frames_;
        std::lock_guard lock(mutex_);
        shown_ = colors;
    }
    void DeviceUpdateMode() override
    {
        std::lock_guard lock(mutex_);
        if(active_mode == 1)
            shown_ = modes[1].colors;
    }

    std::atomic<int>* const frames_;
    std::mutex mutex_;
    Colours shown_;
};

class Host final : public OpenRGBPluginAPIInterface
{
public:
    std::vector<RGBControllerInterface*> listed;
    int alive = 0;

    RGBControllerInterface* CreateVirtualRGBController(RGBController_Setup* setup) override
    {
        ++alive;
        return new RGBController_Virtual(setup);
    }
    void DeleteVirtualRGBController(RGBControllerInterface* controller) override
    {
        --alive;
        delete static_cast<RGBController*>(controller);
    }
    void RegisterVirtualRGBController(RGBControllerInterface* controller) override { listed.push_back(controller); }
    void UnregisterVirtualRGBController(RGBControllerInterface* controller) override
    {
        controller->ClearCallbacks();
        std::erase(listed, controller);
    }

    void LogEntry(const char*, int, unsigned int, const char*, ...) override {}
    void RegisterVirtualRGBControllerInThread(RGBControllerInterface*) override {}
    void UpdateVirtualRGBController(RGBControllerInterface*, RGBController_Setup*) override {}
    void UnregisterVirtualRGBControllerInThread(RGBControllerInterface*) override {}
    void ClearActiveProfile() override {}
    std::vector<std::string> GetProfileList() override { return {}; }
    bool LoadProfile(std::string) override { return false; }
    bool SaveProfileFromPlugin(std::string, std::string, nlohmann::json) override { return false; }
    filesystem::path GetConfigurationDirectory() override { return {}; }
    bool GetDetectionEnabled() override { return false; }
    unsigned int GetDetectionPercent() override { return 100; }
    std::string GetDetectionString() override { return {}; }
    void RescanDevices() override {}
    void WaitForDetection() override {}
    std::vector<RGBControllerInterface*> GetRGBControllers() override { return listed; }
    nlohmann::json GetDeviceDescriptionJSON(RGBControllerInterface*) override { return {}; }
    nlohmann::json GetLEDDescriptionJSON(led) override { return {}; }
    nlohmann::json GetMatrixMapDescriptionJSON(matrix_map_type) override { return {}; }
    nlohmann::json GetModeDescriptionJSON(mode) override { return {}; }
    nlohmann::json GetSegmentDescriptionJSON(segment) override { return {}; }
    nlohmann::json GetZoneDescriptionJSON(zone) override { return {}; }
    RGBControllerInterface* SetDeviceDescriptionJSON(nlohmann::json) override { return nullptr; }
    led SetLEDDescriptionJSON(nlohmann::json) override { return {}; }
    matrix_map_type SetMatrixMapDescriptionJSON(nlohmann::json) override { return {}; }
    mode SetModeDescriptionJSON(nlohmann::json) override { return {}; }
    segment SetSegmentDescriptionJSON(nlohmann::json) override { return {}; }
    zone SetZoneDescriptionJSON(nlohmann::json) override { return {}; }
    bool CompareControllers(RGBControllerInterface*, RGBControllerInterface*) override { return false; }
    std::string DeviceTypeToString(device_type) override { return {}; }
    bool SetModeValuesFromMode(mode&, mode&) override { return false; }
    nlohmann::json GetSettings(std::string) override { return {}; }
    void SaveSettings() override {}
    void SetSettings(std::string, nlohmann::json) override {}
};

void set_static(RGBControllerInterface& controller, RGBColor colour)
{
    controller.SetModeColor(1, 0, colour);
    controller.SetActiveMode(1);
}

// Another thread draws while OpenRGB unloads the plugin, and after.
void unload_while_drawing()
{
    Host host;
    for(int round = 0; round < 20; ++round)
    {
        Lamp lamp("PM1");
        MirrorSet set(host);
        CHECK(host.alive == 0); // the last round's has gone
        set.add(lamp);
        RGBControllerInterface* shown = host.listed.front();
        std::atomic<bool> stop {false};
        std::thread app(
            [&]
            {
                for(RGBColor colour = 1; !stop; ++colour)
                {
                    shown->SetColor(0, colour);
                    shown->UpdateLEDs();
                    shown->UpdateZoneMode(0);
                    // OpenRGB's locks aren't fair. Let the other side in.
                    std::this_thread::sleep_for(200us);
                }
            });
        std::this_thread::sleep_for(5ms);
        set.begin_unload();
        set.remove(lamp);
        std::this_thread::sleep_for(1ms);
        stop = true;
        app.join();
        // OpenRGB's pages may still use it.
        CHECK(host.alive == 1 && host.listed.empty());
        shown->SaveMode();
    }
    // The next Load deletes the last round's, and this host has to be there
    // for it.
    MirrorSet next(host);
    CHECK(host.alive == 0);
}

// OpenRGB unloads the plugin straight after a suspend profile.
void last_update_goes_out()
{
    std::atomic<int> frames {0};
    for(int round = 0; round < 20; ++round)
        Lamp("PM1", &frames).UpdateLEDs();
    CHECK(frames == 20);
}

void state_comes_back_with_the_device()
{
    Host host;
    MirrorSet set(host);
    auto lamp = std::make_unique<Lamp>("PM1");
    set.add(*lamp);
    const auto reconnect = [&](const char* serial = "PM1") -> RGBControllerInterface&
    {
        set.remove(*lamp);
        lamp = std::make_unique<Lamp>(serial);
        set.add(*lamp);
        return *host.listed.front();
    };
    const auto shows = [&](const Lamp::Colours& colours) { return soon([&] { return lamp->shown() == colours; }); };

    set_static(reconnect(), red);
    CHECK(shows({red}));
    auto& back = reconnect();
    CHECK(shows({red}) && back.GetActiveMode() == 1 && back.GetModeColor(1, 0) == red);

    back.SetActiveMode(0);
    back.SetColor(1, red);
    back.UpdateLEDs();
    auto& drawn = reconnect();
    CHECK(shows({0, red, 0, 0}));
    // Lights turned off stay off.
    drawn.SetAllColors(0);
    drawn.UpdateLEDs();
    reconnect();
    CHECK(shows({0, 0, 0, 0}));
    // Nothing has been set on this one, so a new connection sends nothing.
    reconnect("PM2");
    reconnect("PM2");
    std::this_thread::sleep_for(30ms);
    CHECK(lamp->shown().empty());
}

void profile_waits_for_the_device()
{
    Host host;
    std::string profile;
    {
        Lamp lamp("PM1");
        MirrorSet set(host);
        set.add(lamp);
        CHECK(set.save().is_null());
        set_static(*host.listed.front(), red);
        profile = set.save().dump();
    }
    Lamp lamp("PM1");
    MirrorSet set(host);
    set.load(nlohmann::json::parse(profile));
    set.add(lamp);
    CHECK(soon([&] { return lamp.shown() == Lamp::Colours {red}; }));
    for(const char* odd : {"null", "[1]", R"({"PM3": 5})", R"({"PM3": {"mode": "Static", "speed": "fast"}})"})
    {
        Lamp other("PM3");
        set.load(nlohmann::json::parse(odd));
        set.add(other);
        CHECK(host.listed.size() == 2);
        set.remove(other);
    }
}

// The bridge of the golden messages: a mouse that is online and a keyboard
// that sleeps, both with a route. A request gets `status` for an answer.
class Bridge
{
public:
    std::atomic<std::uint8_t> status {0x02};
    const std::string path = std::filesystem::temp_directory_path() / ("hfx-test-" + std::to_string(::getpid()));

    Bridge()
    {
        sockaddr_un address {AF_UNIX, {}};
        path.copy(address.sun_path, sizeof(address.sun_path) - 1);
        ::unlink(path.c_str());
        CHECK(::bind(listener_, reinterpret_cast<sockaddr*>(&address), sizeof(address)) == 0);
        ::listen(listener_, 8);
        accepter_ = std::thread([this] { accept(); });
    }
    ~Bridge()
    {
        stopping_ = true;
        ::shutdown(listener_, SHUT_RDWR);
        accepter_.join();
        for(auto& thread : threads_)
            thread.join();
        ::close(listener_);
        ::unlink(path.c_str());
    }

    void keyboard_is(const char* presence)
    {
        std::lock_guard lock(mutex_);
        snapshot_["receivers"][0]["devices"][1]["presence"] = presence;
        snapshot_["revision"] = std::to_string(++revision_);
    }

private:
    static wire::Json fixture(const std::string& name)
    {
        std::ifstream file(HFX_FIXTURES "/" + name + ".json");
        return wire::Json::parse(file).at("result");
    }

    void accept()
    {
        for(int fd; (fd = ::accept(listener_, nullptr, nullptr)) >= 0;)
            threads_.emplace_back(
                [this, fd]
                { serve(fd, [this](const auto& request, auto& result) { return answer(request, result); }); });
    }

    Reply answer(const wire::Json& request, wire::Json& result)
    {
        const auto method = request["method"].get<std::string>();
        while(method == "wait" && !stopping_
              && request["params"]["state_after"] == wire::Json(std::to_string(revision_)))
            std::this_thread::sleep_for(2ms);
        std::lock_guard lock(mutex_);
        if(method == "hello" || method == "list-routes")
            result = fixture(method + "-reply");
        else if(method == "snapshot")
            result = snapshot_;
        else if(method == "wait")
            result = {{"state", std::to_string(revision_)}, {"routes", "7"}, {"timed_out", false}};
        else if(method == "acquire-lease")
            result = {{"outcome", "granted"}, {"lease_id", "lease-1"}, {"expires_ms", "99"}, {"holder", nullptr}};
        else if(method == "transact")
            result = matched(request, status);
        return Reply::Send;
    }

    const int listener_ = ::socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    std::atomic<bool> stopping_ {false};
    std::mutex mutex_;
    wire::Json snapshot_ = fixture("snapshot-reply");
    std::atomic<int> revision_ {41};
    std::thread accepter_;
    std::vector<std::thread> threads_;
};

void sleeping_device_waits()
{
    Bridge bridge;
    std::atomic<int> built {0}, mice {0}, keyboards {0};
    DiscoveryConfig config;
    config.endpoints = [&] { return std::vector<Endpoint> {{bridge.path, Endpoint::Peer::Any, 0}}; };
    config.make_controller = [&](RouteSession& session, const Route&) -> std::unique_ptr<RGBController>
    {
        ++built;
        // As RazerController does, no answer makes a blank serial.
        const auto answer = session.exchange(Report {0, 0x1f});
        return std::make_unique<Lamp>(answer && (*answer)[0] == 0x02 ? "PM1" : "");
    };
    Discovery discovery(std::move(config),
                        [&](const std::shared_ptr<DiscoveryUpdate>& update)
                        {
                            for(const auto& added : update->added)
                                ++(added->key.ends_with("pointer-00cd") ? mice : keyboards);
                        });
    CHECK(soon([&] { return mice == 1; }) && built == 1 && keyboards == 0);

    // The bridge takes it for awake until a request goes unanswered.
    bridge.status = 0x04;
    bridge.keyboard_is("online");
    CHECK(soon([&] { return built == 2; }));
    bridge.keyboard_is("asleep");
    std::this_thread::sleep_for(50ms);
    CHECK(built == 2 && keyboards == 0);

    bridge.status = 0x02;
    bridge.keyboard_is("online");
    CHECK(soon([&] { return keyboards == 1; }));
}

} // namespace

int main()
{
    unload_while_drawing();
    last_update_goes_out();
    state_comes_back_with_the_device();
    profile_waits_for_the_device();
    sleeping_device_waits();
    return finish("devices");
}
