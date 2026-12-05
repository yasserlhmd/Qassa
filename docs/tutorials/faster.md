# Make Qassa faster

If Qassa feels slow, these steps help the most. Start at the top.

To see what to expect on your computer, read [Will Qassa run on my device?](../devices.md)

## 1. Use the right graphics card driver

Captions, Shorts and export can run on your graphics card. That's often several times faster than the processor, but only with a good driver.

### NVIDIA

Use **NVIDIA's own driver** (often called the "proprietary" driver). Many Linux systems start with a free driver called **nouveau**. Qassa can't use your card with nouveau, so everything runs on the slower processor.

- **Ubuntu / Kubuntu:** open **Driver Manager** (or **Software & Updates → Additional Drivers**), pick the newest NVIDIA driver marked "proprietary", then restart.
- **CachyOS:** NVIDIA's driver is already installed.
- **Windows:** install the latest driver from NVIDIA's website or the NVIDIA app.

### AMD

On Linux, the free **Mesa** driver with **Vulkan** is the right one. It works on every AMD card from the **RX 5000 series on** (the RDNA cards: RX 5000, 6000, 7000 and 9000). You don't need AMD's own driver.

- **Ubuntu / Kubuntu:** `sudo apt install mesa-vulkan-drivers`
- **Arch / CachyOS:** `sudo pacman -S vulkan-radeon`
- **Windows:** install the latest driver from AMD's website.

### Intel

- **Ubuntu / Kubuntu:** `sudo apt install mesa-vulkan-drivers`
- **Arch / CachyOS:** `sudo pacman -S vulkan-intel`
- **Windows:** install the latest driver from Intel's website.

Restart the computer after installing a driver.

## 2. Plug in your laptop

On battery, laptops slow down to save power. Plug in the charger before a long export or before making captions. Also set the power mode to **Performance** or **Balanced**, not **Power saver**.

## 3. Smooth preview copies for 4K and phone video

4K video, and video from phones (often saved as **HEVC**), is heavy to play. The preview may stutter, even on a good computer.

**Smooth preview copies** fix this. Qassa makes a lighter copy of each heavy video and uses it only while you edit. The preview plays smoothly and the timeline reacts at once.

**Your final video always uses the originals.** The export is full quality, exactly as without preview copies.

The copies take some disk space. They live with Qassa's other temporary files and are safe to delete; Qassa makes them again when needed.

## 4. Hardware export

If your computer has a graphics card, or a recent built-in chip that can make video, Qassa uses it to **export much faster**.

If that ever fails (an old driver, an unusual card), Qassa **switches to safe mode by itself** and finishes the export on the processor. Your video still comes out right; it just takes longer. See [Export switched to safe mode](../troubleshooting.md#export-switched-to-safe-mode).

## 5. Close other apps

AI jobs need a lot of memory. Before making captions, Shorts or a long export, close what you don't need: browsers with many tabs, games, other video apps. This matters most on computers with 8 GB of memory.

## 6. Use your own AI key for text jobs

Finding Shorts, harder Ask Qassa requests and translating captions are "text jobs": the AI reads the words and writes back. On a slow computer, they take the longest.

You can send just these text jobs to an online AI service with **your own key** (for example OpenRouter, OpenAI, Gemini, Groq or DeepSeek). They become quick on any computer. Only the words go to the service you picked, never your video. Captions, background and voice clean-up stay on your computer.

See [Can I use ChatGPT or another AI service instead?](../faq.md#can-i-use-chatgpt-or-another-ai-service-instead)

## Also

- Pick the **lighter models** in **AI models** on the home screen. On computers with less than about 12 GB of memory, Qassa does this for you.
- For Shorts, **Quick picks** are instant and need no AI.
- Keep your videos on the computer's own drive or a fast SSD, not a slow USB stick.

> ⚠️ **Not yet verified:** how much faster each step makes Qassa on real home computers. Hardware export and smooth preview copies on Windows and macOS are still being tested.
