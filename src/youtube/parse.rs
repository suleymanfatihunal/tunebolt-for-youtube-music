//! Yanıtları modellere çevirir. Tanınmayan bölümler atlanır, eksik alanlar boş kalır;
//! böylece YouTube bir alanı değiştirince bütün sayfa bozulmaz.

use serde_json::Value;

use crate::youtube::content::{
    Account, Chip, Credit, EditablePlaylist, Item, ItemKind, LibraryState, LikeStatus, Lyrics, Owner, Page, PageHeader,
    PageLink, PlayTarget, PlaylistEdit, PlaylistOption, QueuePage, QueueTrack, Shelf, ShelfLayout, SortOption,
    Subscription, Suggestions, TextRun, Track, TrackTabs,
};

pub fn page(response: &Value) -> Page {
    let mut page = Page::default();
    let contents = &response["contents"];
    let two_column = &contents["twoColumnBrowseResultsRenderer"];
    let tab_lists = [
        &contents["singleColumnBrowseResultsRenderer"]["tabs"],
        &contents["tabbedSearchResultsRenderer"]["tabs"],
        &two_column["tabs"],
    ];
    for tab in tab_lists.into_iter().flat_map(array) {
        add_section_list(&mut page, &tab["tabRenderer"]["content"]["sectionListRenderer"]);
    }
    add_section_list(&mut page, &contents["sectionListRenderer"]);
    add_section_list(&mut page, &two_column["secondaryContents"]["sectionListRenderer"]);
    add_section_list(&mut page, &response["continuationContents"]["sectionListContinuation"]);
    // Podcast bölümleri ve kitaplık ızgarası kendi rafının devamı olarak gelir.
    let continued = first(
        &response["continuationContents"],
        &["musicShelfContinuation", "musicPlaylistShelfContinuation", "gridContinuation"],
    );
    let layout = if continued["items"].is_array() { ShelfLayout::Grid } else { ShelfLayout::List };
    let items: Vec<Item> = array(&continued["contents"]).chain(array(&continued["items"])).filter_map(item).collect();
    if !items.is_empty() {
        page.shelves.push(Shelf { layout, items, ..Default::default() });
        page.continuation = page.continuation.take().or_else(|| next_token(continued));
    }
    for action in array(&response["onResponseReceivedActions"]) {
        let items: Vec<Item> =
            array(&action["appendContinuationItemsAction"]["continuationItems"]).filter_map(item).collect();
        page.continuation = page.continuation.take().or_else(|| {
            array(&action["appendContinuationItemsAction"]["continuationItems"]).find_map(continuation_item)
        });
        if !items.is_empty() {
            page.shelves.push(Shelf { items, ..Default::default() });
        }
    }
    page.header = page.header.take().or_else(|| header(&response["header"]));
    for shelf in &mut page.shelves {
        shelf.sorts.retain_mut(|option| {
            option.token = option.token.as_ref().and_then(|key| string(&response["reloads"][key]));
            option.token.is_some() || option.edit.is_some()
        });
    }
    page
}

/// Kenar menüsündeki oynatma listeleri.
pub fn guide(response: &Value) -> Page {
    let items = array(&response["items"])
        .flat_map(|section| array(&section["guideSectionRenderer"]["items"]))
        .filter_map(|entry| {
            let entry = &entry["guideEntryRenderer"];
            let play = &entry["mouseOverButton"]["musicPlayButtonRenderer"]["playNavigationEndpoint"];
            let mut item = with_endpoints(&[&entry["navigationEndpoint"], play]);
            item.title = plain_text(&entry["formattedTitle"])?;
            item.columns = vec![runs(&entry["formattedSubtitle"])];
            item.pinned = array(&entry["subtitleBadges"])
                .any(|badge| badge["musicInlineBadgeRenderer"]["icon"]["iconType"] == "KEEP");
            Some(with_kind(item)).filter(|item| item.kind == ItemKind::Playlist)
        })
        .collect();
    Page { shelves: vec![Shelf { items, ..Default::default() }], ..Default::default() }
}

/// Bazı listelerin başlığındaki oynat düğmesi hedefini taşımaz; hedef listenin kendisidir.
pub fn complete_playlist(page: &mut Page, browse_id: &str) {
    const PLAY: &str = "wAEB";
    const SHUFFLE: &str = "wAEB8gECKAE%3D";
    let Some(playlist_id) = browse_id.strip_prefix("VL") else { return };
    let has_items = page.shelves.first().is_some_and(|shelf| !shelf.items.is_empty());
    let Some(header) = page.header.as_mut().filter(|_| has_items) else { return };
    let target = |params: &str| PlayTarget {
        playlist_id: Some(playlist_id.into()),
        params: Some(params.into()),
        ..Default::default()
    };
    header.play.get_or_insert_with(|| target(PLAY));
    header.shuffle.get_or_insert_with(|| target(SHUFFLE));
}

/// Yazarken gelen öneriler: önce arama metinleri, sonra doğrudan açılabilen şarkı, sanatçı ve albümler.
/// Site iki ayrı düzen gönderir: her tür kendi bölümünde ya da hepsi tek rafta karışık.
pub fn suggestions(response: &Value) -> Suggestions {
    let mut found = Suggestions::default();
    let sections = array(&response["contents"]).flat_map(|entry| {
        array(&entry["sectionListRenderer"]["contents"]).chain(std::iter::once(entry)).flat_map(|section| {
            let split = array(&section["searchSuggestionsSectionRenderer"]["contents"]);
            split.chain(array(&section["musicShelfRenderer"]["contents"]))
        })
    });
    for entry in sections {
        let text = ["searchSuggestionRenderer", "historySuggestionRenderer"]
            .iter()
            .find_map(|kind| plain_text(&entry[kind]["suggestion"]));
        match text {
            Some(text) => found.texts.push(text),
            None => found.items.extend(item(entry)),
        }
    }
    found
}

pub fn track_tabs(response: &Value, video_id: &str) -> TrackTabs {
    let tabs = &response["contents"]["singleColumnMusicWatchNextResultsRenderer"]["tabbedRenderer"]["watchNextTabbedResultsRenderer"]
        ["tabs"];
    // Sekme adları dile göre değişir, sayfa kimliğinin öneki değişmez.
    let with_prefix = |prefix: &str| {
        array(tabs)
            .filter_map(|tab| page_link(&tab["tabRenderer"]["endpoint"]))
            .map(|link| link.browse_id)
            .find(|id| id.starts_with(prefix))
    };
    let track = array(tabs)
        .flat_map(|tab| {
            array(&tab["tabRenderer"]["content"]["musicQueueRenderer"]["content"]["playlistPanelRenderer"]["contents"])
        })
        .flat_map(|entry| {
            let wrapper = &entry["playlistPanelVideoWrapperRenderer"];
            [entry, &wrapper["primaryRenderer"], &wrapper["counterpart"][0]["counterpartRenderer"]]
        })
        .map(|entry| &entry["playlistPanelVideoRenderer"])
        .find(|item| item["videoId"] == video_id)
        .and_then(track);
    TrackTabs { lyrics: with_prefix("MPLY"), related: with_prefix("MPTR"), track }
}

/// Çalma sırası: ilk istek bütün oynatıcı sayfasıyla, devamı yalnızca liste olarak gelir.
pub fn queue(response: &Value) -> QueuePage {
    let tabs = &response["contents"]["singleColumnMusicWatchNextResultsRenderer"]["tabbedRenderer"]["watchNextTabbedResultsRenderer"]
        ["tabs"];
    let first_page = &tabs[0]["tabRenderer"]["content"]["musicQueueRenderer"]["content"]["playlistPanelRenderer"];
    let panel = if first_page.is_object() {
        first_page
    } else {
        &response["continuationContents"]["playlistPanelContinuation"]
    };
    let mut page = QueuePage {
        playlist_id: string(&panel["playlistId"]),
        continuation: string(
            &first(&panel["continuations"][0], &["nextContinuationData", "nextRadioContinuationData"])["continuation"],
        ),
        ..Default::default()
    };
    for entry in array(&panel["contents"]) {
        let automix = &entry["automixPreviewVideoRenderer"]["content"]["automixPlaylistVideoRenderer"];
        if automix.is_object() {
            page.autoplay = play_target(&automix["navigationEndpoint"]);
            continue;
        }
        let wrapper = &entry["playlistPanelVideoWrapperRenderer"];
        let main = if wrapper.is_object() { &wrapper["primaryRenderer"] } else { entry };
        let Some(mut track) = queue_track(&main["playlistPanelVideoRenderer"]) else { continue };
        track.counterpart =
            queue_track(&wrapper["counterpart"][0]["counterpartRenderer"]["playlistPanelVideoRenderer"]).map(Box::new);
        if main["playlistPanelVideoRenderer"]["selected"] == true {
            page.selected = page.tracks.len();
        }
        page.tracks.push(track);
    }
    page.tabs = page.tracks.get(page.selected).map(|track| track_tabs(response, &track.video_id)).unwrap_or_default();
    page
}

fn queue_track(item: &Value) -> Option<QueueTrack> {
    if item["unplayableText"].is_object() {
        return None;
    }
    let byline = runs(&item["longBylineText"]);
    let credit = |run: &TextRun| Credit { name: run.text.clone(), browse_id: run.browse_id.clone() };
    let linked = |prefixes: &'static [&'static str]| {
        byline.iter().filter(move |run| {
            run.browse_id.as_ref().is_some_and(|id| prefixes.iter().any(|prefix| id.starts_with(prefix)))
        })
    };
    let mut artists: Vec<Credit> = linked(&["UC", "MPLAUC"]).map(credit).collect();
    if artists.is_empty() {
        artists = byline.first().map(credit).into_iter().collect();
    }
    Some(QueueTrack {
        video_id: string(&item["videoId"])?,
        title: plain_text(&item["title"])?,
        artists,
        album: linked(&["MPREb_"]).next().map(credit),
        duration: plain_text(&item["lengthText"]).and_then(|text| clock(&text)).unwrap_or(0),
        thumbnail: string(&array(&item["thumbnail"]["thumbnails"]).last().unwrap_or(&Value::Null)["url"]),
        video_type: video_type(&item["navigationEndpoint"]),
        counterpart: None,
    })
}

/// "4:05" ya da "1:02:03". Fince ve Endonezce yanıtlarda ayraç noktadır: "4.05".
pub fn clock(text: &str) -> Option<u32> {
    let text = text.trim();
    let (_, last) = text.rsplit_once([':', '.'])?;
    let plain = text.starts_with(|c: char| c.is_ascii_digit()) && last.len() == 2;
    let add = |total: u32, part: &str| total.checked_mul(60)?.checked_add(part.parse().ok()?);
    plain.then(|| text.split([':', '.']).try_fold(0u32, add)).flatten()
}

fn track(item: &Value) -> Option<Track> {
    let duration = clock(&plain_text(&item["lengthText"])?)?;
    let artist = runs(&item["shortBylineText"]).into_iter().next()?.text;
    Some(Track { title: plain_text(&item["title"])?, artist, duration })
}

pub fn lyrics(response: &Value) -> Option<Lyrics> {
    let shelf = array(&response["contents"]["sectionListRenderer"]["contents"])
        .find_map(|section| section.get("musicDescriptionShelfRenderer"))?;
    Some(Lyrics { text: plain_text(&shelf["description"])?, source: plain_text(&shelf["footer"]) })
}

fn add_section_list(page: &mut Page, list: &Value) {
    if page.chips.is_empty() {
        page.chips = array(&list["header"]["chipCloudRenderer"]["chips"]).filter_map(chip).collect();
    }
    let mut previous_was_loose = false;
    for section in array(&list["contents"]) {
        if let Some(found) = header(section) {
            page.header.get_or_insert(found);
            continue;
        }
        if let Some(token) = continuation_item(section) {
            page.continuation = Some(token);
            continue;
        }
        let loose = section.get("itemSectionRenderer").is_some();
        let Some(shelf) = shelf(section) else { continue };
        // Arama sonuçları tek öğelik bölümler halinde gelir; ardışık olanlar tek listedir.
        match page.shelves.last_mut() {
            Some(last) if loose && previous_was_loose => last.items.extend(shelf.items),
            _ => page.shelves.push(shelf),
        }
        previous_was_loose = loose;
        if page.continuation.is_none() {
            let shelf = first(section, &["musicPlaylistShelfRenderer", "musicShelfRenderer"]);
            page.continuation = array(&shelf["contents"]).find_map(continuation_item).or_else(|| next_token(shelf));
        }
    }
    // Uzun listenin kalan şarkıları, listenin altındaki bölümlerden önce gelir.
    if let Some(token) = next_token(list) {
        match page.continuation {
            Some(_) => page.after = Some(token),
            None => page.continuation = Some(token),
        }
    }
}

fn next_token(list: &Value) -> Option<String> {
    string(&list["continuations"][0]["nextContinuationData"]["continuation"])
}

fn continuation_item(value: &Value) -> Option<String> {
    let endpoint = &value["continuationItemRenderer"]["continuationEndpoint"];
    string(&endpoint["continuationCommand"]["token"]).or_else(|| {
        array(&endpoint["commandExecutorCommand"]["commands"])
            .find_map(|command| string(&command["continuationCommand"]["token"]))
    })
}

fn chip(value: &Value) -> Option<Chip> {
    let chip = &value["chipCloudChipRenderer"];
    let endpoint = &chip["navigationEndpoint"];
    Some(Chip {
        label: plain_text(&chip["text"])?,
        selected: chip["isSelected"].as_bool().unwrap_or(false),
        params: string(&first(endpoint, &["browseEndpoint", "searchEndpoint"])["params"])?,
    })
}

fn shelf(section: &Value) -> Option<Shelf> {
    let card = &section["musicCardShelfRenderer"];
    if card.is_object() {
        let mut items = vec![top_result(card)?];
        items.extend(array(&card["contents"]).filter_map(item));
        return Some(Shelf { layout: ShelfLayout::TopResult, items, ..Default::default() });
    }
    let speed_dial = &section["musicGridCarouselShelfViewModel"];
    if speed_dial.is_object() {
        return speed_dial_shelf(speed_dial);
    }
    let (body, layout) = [
        ("musicCarouselShelfRenderer", ShelfLayout::Carousel),
        ("musicImmersiveCarouselShelfRenderer", ShelfLayout::Carousel),
        ("musicPlaylistShelfRenderer", ShelfLayout::List),
        ("musicShelfRenderer", ShelfLayout::List),
        ("itemSectionRenderer", ShelfLayout::List),
        ("gridRenderer", ShelfLayout::Grid),
    ]
    .into_iter()
    .find_map(|(key, layout)| section.get(key).map(|body| (body, layout)))?;

    // Kitaplık, ızgarayı bir itemSectionRenderer içinde gönderir.
    if let Some(grid) = array(&body["contents"]).find(|entry| entry.get("gridRenderer").is_some()) {
        return shelf(grid);
    }
    let items: Vec<Item> = array(&body["contents"]).chain(array(&body["items"])).filter_map(item).collect();
    if items.is_empty() {
        return None;
    }
    // Hızlı seçimler gibi raflar kart yerine dörderli satır sütunları taşır.
    let has_rows = body["contents"][0].get("musicResponsiveListItemRenderer").is_some();
    let layout = if layout == ShelfLayout::Carousel && has_rows { ShelfLayout::RowCarousel } else { layout };
    let header = first(
        &body["header"],
        &[
            "musicCarouselShelfBasicHeaderRenderer",
            "musicImmersiveCarouselShelfBasicHeaderRenderer",
            "gridHeaderRenderer",
        ],
    );
    let title = if header.is_object() { &header["title"] } else { &body["title"] };
    let more_button = &header["moreContentButton"]["buttonRenderer"];
    Some(Shelf {
        layout,
        title: plain_text(title),
        strapline: plain_text(&header["strapline"]),
        more: page_link(&title["runs"][0]["navigationEndpoint"])
            .or_else(|| page_link(&more_button["navigationEndpoint"]))
            .or_else(|| page_link(&body["bottomEndpoint"])),
        more_label: plain_text(&more_button["text"]),
        play_all: play_target(&more_button["navigationEndpoint"]),
        sorts: sort_options(&body["header"]["musicSideAlignedItemRenderer"]),
        items,
    })
}

/// Belirteçler ayrı listede gelir; burada yalnızca anahtarları vardır, `page` belirteçle değiştirir.
fn sort_options(header: &Value) -> Vec<SortOption> {
    array(&header["startItems"])
        .chain(array(&header["endItems"]))
        .flat_map(|entry| array(&entry["sortFilterSubMenuRenderer"]["subMenuItems"]))
        .filter_map(|option| {
            let endpoint = first(option, &["navigationEndpoint", "serviceEndpoint"]);
            Some(SortOption {
                label: string(&option["title"])?,
                selected: option["selected"].as_bool().unwrap_or(false),
                token: string(&endpoint["executeEntityCommand"]["commandEntityKey"]),
                edit: sort_edit(&endpoint["playlistEditEndpoint"]["actions"][0]),
            })
        })
        .collect()
}

fn sort_edit(action: &Value) -> Option<PlaylistEdit> {
    let order = action["playlistVideoOrder"].as_u64().map(|value| PlaylistEdit::Order { value });
    order.or_else(|| {
        let value = action["playlistDynamicSortPreference"].as_u64()?;
        Some(PlaylistEdit::SortPreference { value })
    })
}

fn speed_dial_shelf(body: &Value) -> Option<Shelf> {
    let items: Vec<Item> =
        array(&body["contents"]).filter_map(|entry| speed_dial_item(&entry["lockupViewModel"])).collect();
    let button = &body["headerTrailingButton"]["buttonViewModel"];
    (!items.is_empty()).then(|| Shelf {
        layout: ShelfLayout::SpeedDial,
        title: string(&body["header"]["sectionHeaderViewModel"]["headline"]["content"]),
        more: page_link(&button["onTap"]["innertubeCommand"]),
        more_label: string(&button["title"]),
        items,
        ..Default::default()
    })
}

fn on_tap(view_model: &Value) -> &Value {
    &view_model["rendererContext"]["commandContext"]["onTap"]["innertubeCommand"]
}

fn speed_dial_item(card: &Value) -> Option<Item> {
    let image = &card["contentImage"]["thumbnailViewModel"];
    let play = array(&image["overlays"])
        .map(|overlay| on_tap(&overlay["thumbnailHoverOverlayViewModel"]))
        .find(|c| c.is_object());
    let mut item = with_endpoints(&[on_tap(card), play.unwrap_or(&Value::Null)]);
    item.title = string(&card["metadata"]["lockupMetadataViewModel"]["title"]["content"])?;
    item.thumbnail = largest_source(image);
    item.pinned = array(&image["overlays"]).any(|overlay| overlay.get("thumbnailOverlayBadgeViewModel").is_some());
    Some(with_kind(item))
}

fn item(value: &Value) -> Option<Item> {
    let row = &value["musicResponsiveListItemRenderer"];
    if row.is_object() {
        return list_item(row);
    }
    let card = &value["musicTwoRowItemRenderer"];
    if card.is_object() {
        return card_item(card);
    }
    let episode = &value["musicMultiRowListItemRenderer"];
    if episode.is_object() {
        return episode_item(episode);
    }
    button_item(&value["musicNavigationButtonRenderer"])
}

fn episode_item(row: &Value) -> Option<Item> {
    let mut item = with_endpoints(&[&row["onTap"], play_endpoint(&row["overlay"])]);
    item.video_id.as_ref()?;
    item.title = plain_text(&row["title"])?;
    // Süre, "433 B görüntüleme • " gibi biten alt yazının devamıdır.
    let progress = &row["playbackProgress"]["musicPlaybackProgressRenderer"]["durationText"];
    item.duration = array(&progress["runs"]).filter_map(|run| string(&run["text"])).find(|text| !is_separator(text));
    let mut subtitle = runs(&row["subtitle"]);
    while subtitle.last().is_some_and(|run| is_separator(&run.text)) {
        subtitle.pop();
    }
    let detail = if row["secondTitle"].is_object() { &row["secondTitle"] } else { &row["description"] };
    item.columns = vec![subtitle, runs(detail)];
    item.thumbnail = thumbnail(&row["thumbnail"]);
    item.link = None;
    item.kind = ItemKind::Episode;
    Some(item)
}

fn is_separator(text: &str) -> bool {
    text.trim() == "•"
}

fn button_item(button: &Value) -> Option<Item> {
    Some(Item {
        kind: ItemKind::Button,
        title: plain_text(&button["buttonText"])?,
        link: Some(page_link(&button["clickCommand"])?),
        // Renk ARGB sayısı olarak gelir.
        color: button["solid"]["leftStripeColor"].as_u64().map(|argb| format!("#{:06x}", argb & 0xff_ffff)),
        icon: string(&button["iconStyle"]["icon"]["iconType"]),
        ..Default::default()
    })
}

fn list_item(row: &Value) -> Option<Item> {
    let mut columns = array(&row["flexColumns"]).map(|column| {
        let text = &column["musicResponsiveListItemFlexColumnRenderer"]["text"];
        (text, runs(text))
    });
    let (title_text, title_runs) = columns.next()?;
    let title: String = title_runs.into_iter().map(|run| run.text).collect();
    if title.is_empty() {
        return None;
    }
    let title_endpoint = &title_text["runs"][0]["navigationEndpoint"];
    let endpoints = [title_endpoint, &row["navigationEndpoint"], play_endpoint(&row["overlay"])];
    let mut item = with_endpoints(&endpoints);
    item.title = title;
    item.columns = columns.map(|(_, runs)| runs).filter(|runs| !runs.is_empty()).collect();
    item.thumbnail = thumbnail(&row["thumbnail"]);
    item.video_id = item.video_id.or_else(|| string(&row["playlistItemData"]["videoId"]));
    item.duration = plain_text(&row["fixedColumns"][0]["musicResponsiveListItemFixedColumnRenderer"]["text"]);
    item.index = plain_text(&row["index"])
        .or_else(|| plain_text(&row["customIndexColumn"]["musicCustomIndexColumnRenderer"]["text"]));
    item.explicit = is_explicit(&row["badges"]);
    item.like = like_status(&row["menu"]);
    item.set_video_id = string(&row["playlistItemData"]["playlistSetVideoId"]);
    Some(with_kind(item))
}

fn card_item(card: &Value) -> Option<Item> {
    let mut item = with_endpoints(&[&card["navigationEndpoint"], play_endpoint(&card["thumbnailOverlay"])]);
    item.title = plain_text(&card["title"])?;
    item.columns = Some(runs(&card["subtitle"])).filter(|runs| !runs.is_empty()).into_iter().collect();
    item.thumbnail = thumbnail(&card["thumbnailRenderer"]);
    item.explicit = is_explicit(&card["subtitleBadges"]);
    Some(with_kind(item))
}

fn top_result(card: &Value) -> Option<Item> {
    let mut item = with_endpoints(&[&card["title"]["runs"][0]["navigationEndpoint"], &card["onTap"]]);
    item.title = plain_text(&card["title"])?;
    item.columns = Some(runs(&card["subtitle"])).filter(|runs| !runs.is_empty()).into_iter().collect();
    item.thumbnail = thumbnail(&card["thumbnail"]);
    Some(with_kind(item))
}

fn header(value: &Value) -> Option<PageHeader> {
    // Kullanıcının kendi listesinde asıl başlık düzenleme başlığının içindedir.
    let own = &value["musicEditablePlaylistDetailHeaderRenderer"];
    if own.is_object() {
        let mut parsed = header(&own["header"])?;
        let edit = &own["editHeader"]["musicPlaylistEditHeaderRenderer"];
        parsed.library = None;
        parsed.editable =
            string(&own["playlistId"]).or_else(|| string(&edit["playlistId"])).map(|playlist_id| EditablePlaylist {
                playlist_id,
                privacy: serde_json::from_value(edit["privacy"].clone()).unwrap_or_default(),
            });
        return Some(parsed);
    }
    let (body, kind) = [
        ("musicImmersiveHeaderRenderer", ItemKind::Artist),
        ("musicVisualHeaderRenderer", ItemKind::Artist),
        ("musicResponsiveHeaderRenderer", ItemKind::Album),
        ("musicDetailHeaderRenderer", ItemKind::Album),
        ("musicHeaderRenderer", ItemKind::Other),
    ]
    .into_iter()
    .find_map(|(key, kind)| value.get(key).map(|body| (body, kind)))?;
    let listeners = runs(&body["monthlyListenerCount"]);
    let description = &body["description"];
    let nested = &description["musicDescriptionShelfRenderer"]["description"];
    let buttons = || array(&body["buttons"]);
    let menu_targets = buttons().flat_map(|button| array(&button["menuRenderer"]["items"])).filter_map(|entry| {
        let entry = &entry["menuNavigationItemRenderer"];
        Some((entry["icon"]["iconType"].as_str()?, play_target(&entry["navigationEndpoint"])?))
    });
    let mut shuffle = play_target(&body["playButton"]["buttonRenderer"]["navigationEndpoint"]);
    let mut radio = play_target(&body["startRadioButton"]["buttonRenderer"]["navigationEndpoint"]);
    for (icon, target) in menu_targets {
        match icon {
            "MUSIC_SHUFFLE" => shuffle = shuffle.or(Some(target)),
            "MIX" => radio = radio.or(Some(target)),
            _ => {}
        }
    }
    let subscribe = &body["subscriptionButton"]["subscribeButtonRenderer"];
    Some(PageHeader {
        kind,
        library: buttons().find_map(library_state),
        subscription: string(&subscribe["channelId"]).map(|channel_id| Subscription {
            channel_id,
            subscribed: subscribe["subscribed"].as_bool().unwrap_or(false),
            count: plain_text(&subscribe["subscriberCountText"]),
        }),
        editable: None,
        owner: owner(&body["facepile"]["avatarStackViewModel"]),
        play: buttons().find_map(|button| play_target(&button["musicPlayButtonRenderer"]["playNavigationEndpoint"])),
        shuffle,
        radio,
        title: plain_text(&body["title"])?,
        strapline: runs(&body["straplineTextOne"]),
        subtitle: if listeners.is_empty() { runs(&body["subtitle"]) } else { listeners },
        second_subtitle: runs(&body["secondSubtitle"]),
        description: plain_text(if nested.is_object() { nested } else { description }),
        thumbnail: thumbnail(&body["thumbnail"]).or_else(|| thumbnail(&body["foregroundThumbnail"])),
    })
}

fn owner(stack: &Value) -> Option<Owner> {
    Some(Owner {
        name: string(&stack["text"]["content"])?,
        photo: largest_source(&stack["avatars"][0]["avatarViewModel"]),
        browse_id: page_link(on_tap(stack)).map(|link| link.browse_id),
    })
}

/// Kitaplık düğmesi, kaydedilecek listenin kimliğini kendi beğeni uç noktasında taşır.
fn library_state(button: &Value) -> Option<LibraryState> {
    let toggle = &button["toggleButtonRenderer"];
    let playlist_id = ["defaultServiceEndpoint", "toggledServiceEndpoint"]
        .iter()
        .find_map(|key| string(&toggle[*key]["likeEndpoint"]["target"]["playlistId"]))?;
    Some(LibraryState { playlist_id, saved: toggle["isToggled"].as_bool().unwrap_or(false) })
}

fn like_status(menu: &Value) -> Option<LikeStatus> {
    array(&menu["menuRenderer"]["topLevelButtons"])
        .map(|button| &button["likeButtonRenderer"]["likeStatus"])
        .find(|status| status.is_string())
        .and_then(|status| serde_json::from_value(status.clone()).ok())
}

/// Çerez gönderildiği halde site isteği oturumsuz saydı.
pub fn logged_out(response: &Value) -> bool {
    array(&response["responseContext"]["serviceTrackingParams"])
        .flat_map(|service| array(&service["params"]))
        .any(|param| param["key"] == "logged_in" && param["value"] == "0")
}

/// Çalan şarkının beğeni düğmesi.
pub fn rating(response: &Value) -> LikeStatus {
    array(&response["playerOverlays"]["playerOverlayRenderer"]["actions"])
        .map(|action| &action["likeButtonRenderer"]["likeStatus"])
        .find(|status| status.is_string())
        .and_then(|status| serde_json::from_value(status.clone()).ok())
        .unwrap_or_default()
}

pub fn account(response: &Value) -> Option<Account> {
    let header = array(&response["actions"])
        .map(|action| &action["openPopupAction"]["popup"]["multiPageMenuRenderer"]["header"])
        .find_map(|header| header.get("activeAccountHeaderRenderer"))?;
    Some(Account {
        name: plain_text(&header["accountName"])?,
        detail: plain_text(&header["channelHandle"]).or_else(|| plain_text(&header["email"])),
        photo: array(&header["accountPhoto"]["thumbnails"]).last().and_then(|photo| string(&photo["url"])),
    })
}

pub fn playlist_options(response: &Value) -> Vec<PlaylistOption> {
    array(&response["contents"])
        .flat_map(|content| array(&content["addToPlaylistRenderer"]["playlists"]))
        .filter_map(|entry| {
            let option = &entry["playlistAddToOptionRenderer"];
            Some(PlaylistOption {
                playlist_id: string(&option["playlistId"])?,
                title: plain_text(&option["title"])?,
                detail: plain_text(&option["shortBylineText"]),
                thumbnail: thumbnail(&option["thumbnailRenderer"])
                    .or_else(|| string(&array(&option["thumbnail"]["thumbnails"]).last()?["url"])),
                contains: matches!(option["containsSelectedVideos"].as_str(), Some("ALL" | "SOME")),
            })
        })
        .collect()
}

fn video_type(endpoint: &Value) -> Option<String> {
    let config = &endpoint["watchEndpoint"]["watchEndpointMusicSupportedConfigs"]["watchEndpointMusicConfig"];
    string(&config["musicVideoType"])
}

fn play_target(endpoint: &Value) -> Option<PlayTarget> {
    let watch = first(endpoint, &["watchEndpoint", "watchPlaylistEndpoint"]);
    let target = PlayTarget {
        video_id: string(&watch["videoId"]),
        playlist_id: string(&watch["playlistId"]),
        params: string(&watch["params"]),
        video_type: video_type(endpoint),
    };
    (target.video_id.is_some() || target.playlist_id.is_some()).then_some(target)
}

fn play_endpoint(overlay: &Value) -> &Value {
    &overlay["musicItemThumbnailOverlayRenderer"]["content"]["musicPlayButtonRenderer"]["playNavigationEndpoint"]
}

/// İlk bulunan değer kazanır: uç noktalar önem sırasıyla verilir.
fn with_endpoints(endpoints: &[&Value]) -> Item {
    let find = |read: fn(&Value) -> Option<String>| endpoints.iter().find_map(|endpoint| read(endpoint));
    Item {
        video_id: find(|e| string(&e["watchEndpoint"]["videoId"])),
        playlist_id: find(|e| string(&first(e, &["watchEndpoint", "watchPlaylistEndpoint"])["playlistId"])),
        video_type: find(video_type),
        link: endpoints.iter().find_map(|endpoint| page_link(endpoint)),
        ..Default::default()
    }
}

fn with_kind(mut item: Item) -> Item {
    item.kind = match &item.link {
        Some(link) => kind_of(&link.browse_id),
        None if item.video_id.is_some() => ItemKind::Track,
        None => ItemKind::Other,
    };
    // Kapağın "çal" düğmesi albüm ve listelerde de bir şarkıyı gösterebilir.
    if matches!(item.kind, ItemKind::Album | ItemKind::Playlist | ItemKind::Artist) {
        item.video_id = None;
    }
    item
}

fn kind_of(browse_id: &str) -> ItemKind {
    const PREFIXES: [(&str, ItemKind); 5] = [
        ("MPREb_", ItemKind::Album),
        ("MPSP", ItemKind::Podcast),
        ("MPLAUC", ItemKind::Artist),
        ("UC", ItemKind::Artist),
        ("VL", ItemKind::Playlist),
    ];
    PREFIXES.iter().find(|(prefix, _)| browse_id.starts_with(prefix)).map_or(ItemKind::Other, |(_, kind)| *kind)
}

fn page_link(endpoint: &Value) -> Option<PageLink> {
    let browse = &endpoint["browseEndpoint"];
    Some(PageLink { browse_id: string(&browse["browseId"])?, params: string(&browse["params"]) })
}

fn is_explicit(badges: &Value) -> bool {
    array(badges).any(|badge| badge["musicInlineBadgeRenderer"]["icon"]["iconType"] == "MUSIC_EXPLICIT_BADGE")
}

/// En büyük görsel sonda gelir.
fn thumbnail(value: &Value) -> Option<String> {
    let renderer = first(value, &["musicThumbnailRenderer", "croppedSquareThumbnailRenderer"]);
    string(&array(&renderer["thumbnail"]["thumbnails"]).last()?["url"])
}

/// Yeni biçimli bölümlerin görseli; en büyüğü yine sondadır.
fn largest_source(view_model: &Value) -> Option<String> {
    string(&array(&view_model["image"]["sources"]).last()?["url"])
}

fn runs(text: &Value) -> Vec<TextRun> {
    array(&text["runs"])
        .filter_map(|run| {
            Some(TextRun {
                text: string(&run["text"])?,
                browse_id: string(&run["navigationEndpoint"]["browseEndpoint"]["browseId"]),
            })
        })
        .collect()
}

fn plain_text(text: &Value) -> Option<String> {
    let joined: String = runs(text).into_iter().map(|run| run.text).collect();
    Some(joined).filter(|text| !text.is_empty())
}

fn string(value: &Value) -> Option<String> {
    value.as_str().filter(|text| !text.is_empty()).map(str::to_owned)
}

fn array(value: &Value) -> impl DoubleEndedIterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn first<'a>(value: &'a Value, keys: &[&str]) -> &'a Value {
    keys.iter().find_map(|key| value.get(key)).unwrap_or(&Value::Null)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::youtube::content::Privacy;

    fn fixture(json: &str) -> Value {
        serde_json::from_str(json).unwrap_or_default()
    }

    fn text(runs: &[TextRun]) -> String {
        runs.iter().map(|run| run.text.as_str()).collect()
    }

    #[test]
    fn parses_a_queue_with_clips_and_autoplay() {
        let row = |id: &str, kind: &str, selected: bool| {
            json!({ "playlistPanelVideoRenderer": {
                "videoId": id, "title": { "runs": [{ "text": id }] }, "selected": selected,
                "lengthText": { "runs": [{ "text": "3:05" }] },
                "longBylineText": { "runs": [
                    { "text": "Biri", "navigationEndpoint": { "browseEndpoint": { "browseId": "UC1" } } },
                    { "text": " • " },
                    { "text": "Albüm", "navigationEndpoint": { "browseEndpoint": { "browseId": "MPREb_1" } } },
                ] },
                "navigationEndpoint": { "watchEndpoint": { "watchEndpointMusicSupportedConfigs":
                    { "watchEndpointMusicConfig": { "musicVideoType": kind } } } },
            } })
        };
        let wrapped = json!({ "playlistPanelVideoWrapperRenderer": {
            "primaryRenderer": row("b", "MUSIC_VIDEO_TYPE_ATV", true),
            "counterpart": [{ "counterpartRenderer": row("klip", "MUSIC_VIDEO_TYPE_OMV", false) }],
        } });
        let automix = json!({ "automixPreviewVideoRenderer": { "content": { "automixPlaylistVideoRenderer":
            { "navigationEndpoint": { "watchPlaylistEndpoint": { "playlistId": "RDx" } } } } } });
        let panel = json!({ "playlistId": "PL1",
            "contents": [row("a", "MUSIC_VIDEO_TYPE_ATV", false), wrapped, automix],
            "continuations": [{ "nextRadioContinuationData": { "continuation": "devam" } }] });
        let response = json!({ "contents": { "singleColumnMusicWatchNextResultsRenderer": { "tabbedRenderer":
            { "watchNextTabbedResultsRenderer": { "tabs": [{ "tabRenderer": { "content": { "musicQueueRenderer":
                { "content": { "playlistPanelRenderer": panel } } } } }] } } } } });
        let page = queue(&response);
        assert_eq!((page.tracks.len(), page.selected), (2, 1));
        assert_eq!(page.continuation.as_deref(), Some("devam"));
        assert_eq!(page.autoplay.and_then(|target| target.playlist_id).as_deref(), Some("RDx"));
        let track = &page.tracks[1];
        assert_eq!((track.duration, track.artist_line().as_str()), (185, "Biri"));
        assert_eq!(track.album.as_ref().map(|album| album.name.as_str()), Some("Albüm"));
        assert_eq!(track.counterpart.as_ref().map(|clip| clip.video_id.as_str()), Some("klip"));
        assert!(track.is_song());
    }

    #[test]
    fn parses_home() {
        let page = page(&fixture(include_str!("../../tests/fixtures/home.json")));
        assert_eq!(page.chips.first().map(|chip| chip.label.as_str()), Some("Enerjik"));
        // Zevk seçici bölümü tanınmaz ve atlanır.
        assert_eq!(page.shelves.len(), 1);
        let shelf = &page.shelves[0];
        assert_eq!((shelf.layout, shelf.title.as_deref()), (ShelfLayout::RowCarousel, Some("Şarkı mix'leri")));
        let song = &shelf.items[0];
        assert_eq!((song.kind, song.title.as_str()), (ItemKind::Track, "Ha Leylim"));
        assert_eq!(song.video_id.as_deref(), Some("OW666AK0_YA"));
        assert_eq!(song.playlist_id.as_deref(), Some("RDAMVMOW666AK0_YA"));
        assert_eq!(text(&song.columns[0]), "Mabel Matiz • 41 Mn dinlenme");
        assert_eq!(song.columns[0][0].browse_id.as_deref(), Some("UCeHch28L__s_rBqZAqKa0zA"));
        // Boş üçüncü sütun atılır.
        assert_eq!(shelf.items[1].columns.len(), 1);
        assert_eq!(page.continuation.as_deref(), Some("HOME_NEXT"));
    }

    #[test]
    fn parses_search_and_joins_single_item_sections() {
        let page = page(&fixture(include_str!("../../tests/fixtures/search.json")));
        assert_eq!(page.chips[0].params, "FILTER_ARTISTS");
        assert_eq!(page.shelves.len(), 2);
        let top = &page.shelves[0];
        assert_eq!(top.layout, ShelfLayout::TopResult);
        assert_eq!((top.items[0].kind, top.items[0].title.as_str()), (ItemKind::Artist, "Mabel Matiz"));
        assert_eq!(top.items[1].kind, ItemKind::Album);
        let kinds: Vec<_> = page.shelves[1].items.iter().map(|item| item.kind).collect();
        assert_eq!(kinds, [ItemKind::Playlist, ItemKind::Track]);
    }

    #[test]
    fn parses_artist() {
        let page = page(&fixture(include_str!("../../tests/fixtures/artist.json")));
        let header = page.header.unwrap_or_default();
        assert_eq!((header.kind, header.title.as_str()), (ItemKind::Artist, "Mabel Matiz"));
        assert_eq!(text(&header.subtitle), "Aylık kitle: 30,8 Mn");
        let [songs, albums] = page.shelves.as_slice() else { unreachable!("iki raf beklenir") };
        assert_eq!(songs.layout, ShelfLayout::List);
        assert!(songs.more.as_ref().is_some_and(|more| more.browse_id.starts_with("VLOLAK5uy")));
        assert_eq!(songs.items[0].columns.len(), 3);
        assert_eq!((albums.items[0].kind, albums.items[0].explicit), (ItemKind::Album, true));
        assert_eq!(albums.items[0].video_id, None);
    }

    #[test]
    fn parses_album() {
        let page = page(&fixture(include_str!("../../tests/fixtures/album.json")));
        let header = page.header.unwrap_or_default();
        assert_eq!((header.kind, header.title.as_str()), (ItemKind::Album, "Maya"));
        assert_eq!(text(&header.strapline), "Mabel Matiz");
        assert_eq!(text(&header.second_subtitle), "23 şarkı • 1 saat 39 dakika");
        assert_eq!(header.description.as_deref(), Some("Dördüncü stüdyo albümü."));
        let track = &page.shelves[0].items[0];
        assert_eq!((track.index.as_deref(), track.duration.as_deref()), (Some("1"), Some("1:37")));
        assert_eq!(text(&track.columns[0]), "408 B dinlenme");
    }

    #[test]
    fn parses_suggestions() {
        let found = suggestions(&fixture(include_str!("../../tests/fixtures/suggestions.json")));
        assert_eq!(found.texts, ["mabel matiz", "mabel matiz ha leylim"]);
        assert_eq!((found.items.len(), found.items[0].kind), (1, ItemKind::Artist));
    }

    #[test]
    fn suggestions_mixed_in_one_shelf_are_found_too() {
        let mut response = fixture(include_str!("../../tests/fixtures/suggestions-mixed.json"));
        let found = suggestions(&response);
        assert_eq!(found.texts, ["tarkan", "tarkan kiss kiss"]);
        let [artist, song] = found.items.as_slice() else { unreachable!("{found:?}") };
        assert_eq!((artist.kind, artist.video_id.as_ref()), (ItemKind::Artist, None));
        assert_eq!((song.kind, song.title.as_str()), (ItemKind::Track, "Simarik"));
        assert!(song.video_id.is_some() && song.thumbnail.is_some());
        // Oturum açıkken eski aramalar ayrı bir türle gelir.
        let shelf = &mut response["contents"][0]["sectionListRenderer"]["contents"][0]["musicShelfRenderer"];
        shelf["contents"][0] =
            json!({ "historySuggestionRenderer": { "suggestion": { "runs": [{ "text": "eski arama" }] } } });
        assert_eq!(suggestions(&response).texts, ["eski arama", "tarkan kiss kiss"]);
    }

    #[test]
    fn parses_header_buttons() {
        let header = header(&serde_json::json!({ "musicResponsiveHeaderRenderer": {
            "title": { "runs": [{ "text": "Maya" }] },
            "buttons": [
                { "toggleButtonRenderer": {} },
                { "musicPlayButtonRenderer": { "playNavigationEndpoint": { "watchPlaylistEndpoint": { "playlistId": "OLAK" } } } },
                { "menuRenderer": { "items": [{ "menuNavigationItemRenderer": {
                    "icon": { "iconType": "MUSIC_SHUFFLE" },
                    "navigationEndpoint": { "watchPlaylistEndpoint": { "playlistId": "OLAK", "params": "SHUFFLE" } }
                } }] } }
            ]
        } }))
        .unwrap_or_default();
        assert_eq!(header.play.and_then(|target| target.playlist_id).as_deref(), Some("OLAK"));
        assert_eq!(header.shuffle.and_then(|target| target.params).as_deref(), Some("SHUFFLE"));
        assert_eq!(header.radio, None);
    }

    #[test]
    fn parses_category_buttons_and_episodes() {
        let page = page(&json!({ "contents": { "sectionListRenderer": { "contents": [
            { "gridRenderer": { "items": [
                { "musicNavigationButtonRenderer": {
                    "buttonText": { "runs": [{ "text": "Listeler" }] },
                    "iconStyle": { "icon": { "iconType": "TRENDING_UP" } },
                    "clickCommand": { "browseEndpoint": { "browseId": "FEmusic_charts" } } } },
                { "musicNavigationButtonRenderer": {
                    "buttonText": { "runs": [{ "text": "Gevşeme" }] },
                    "solid": { "leftStripeColor": 4278232339_u32 },
                    "clickCommand": { "browseEndpoint": { "browseId": "FEmusic_moods", "params": "p" } } } } ] } },
            { "musicCarouselShelfRenderer": { "contents": [{ "musicMultiRowListItemRenderer": {
                "title": { "runs": [{ "text": "Bölüm" }] },
                "subtitle": { "runs": [{ "text": "433 B görüntüleme" }, { "text": " • " }] },
                "secondTitle": { "runs": [{ "text": "Podcast" }] },
                "playbackProgress": { "musicPlaybackProgressRenderer": {
                    "durationText": { "runs": [{ "text": " • " }, { "text": "19 dk." }] } } },
                "onTap": { "watchEndpoint": { "videoId": "v1" } } } }] } }
        ] } } }));
        let buttons = &page.shelves[0].items;
        assert_eq!((buttons[0].kind, buttons[0].icon.as_deref()), (ItemKind::Button, Some("TRENDING_UP")));
        assert_eq!(buttons[1].color.as_deref(), Some("#00a513"));
        assert_eq!(buttons[1].link.as_ref().and_then(|link| link.params.as_deref()), Some("p"));
        let episode = &page.shelves[1].items[0];
        assert_eq!((episode.kind, episode.video_id.as_deref()), (ItemKind::Episode, Some("v1")));
        assert_eq!(episode.duration.as_deref(), Some("19 dk."));
        assert_eq!(text(&episode.columns[0]), "433 B görüntüleme");
        assert_eq!(text(&episode.columns[1]), "Podcast");
    }

    #[test]
    fn a_long_list_continues_before_the_sections_below_it() {
        let option = |label: &str, key: &str, selected: bool| {
            json!({ "title": label, "selected": selected,
                "navigationEndpoint": { "executeEntityCommand": { "commandEntityKey": key } } })
        };
        let list = json!({ "contents": [{ "musicPlaylistShelfRenderer": {
                "header": { "musicSideAlignedItemRenderer": { "startItems": [{ "sortFilterSubMenuRenderer": {
                    "subMenuItems": [option("Manuel", "k1", true), option("Başlık", "k2", false), option("?", "k3", false),
                        { "title": "Eskiden yeniye", "serviceEndpoint": { "playlistEditEndpoint": { "actions": [{ "playlistVideoOrder": 2 }] } } }] } }] } },
                "contents": [
                    { "musicResponsiveListItemRenderer": { "playlistItemData": { "videoId": "v1" }, "flexColumns": [
                        { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Şarkı" }] } } }] } },
                    { "continuationItemRenderer": { "continuationEndpoint": { "continuationCommand": { "token": "ROWS" } } } }] } }],
            "continuations": [{ "nextContinuationData": { "continuation": "BELOW" } }] });
        let reloads = json!({ "k1": "MANUAL", "k2": "TITLE" });
        let opened = page(&json!({ "reloads": reloads, "contents": { "twoColumnBrowseResultsRenderer": {
            "secondaryContents": { "sectionListRenderer": list } } } }));
        let sorted = page(&json!({ "reloads": reloads, "continuationContents": { "sectionListContinuation": list } }));
        for page in [opened, sorted] {
            assert_eq!((page.continuation.as_deref(), page.after.as_deref()), (Some("ROWS"), Some("BELOW")));
            // Ne belirteci ne düzenlemesi olan seçenek gösterilmez.
            let sorts: Vec<_> =
                page.shelves[0].sorts.iter().map(|s| (&*s.label, s.selected, s.token.as_deref())).collect();
            assert_eq!(
                sorts,
                [("Manuel", true, Some("MANUAL")), ("Başlık", false, Some("TITLE")), ("Eskiden yeniye", false, None)]
            );
            assert_eq!(page.shelves[0].sorts[2].edit, Some(PlaylistEdit::Order { value: 2 }));
        }
    }

    #[test]
    fn continues_a_single_shelf() {
        let page = page(&json!({ "continuationContents": { "musicShelfContinuation": {
            "contents": [{ "musicMultiRowListItemRenderer": {
                "title": { "runs": [{ "text": "Bölüm" }] }, "onTap": { "watchEndpoint": { "videoId": "v1" } } } }],
            "continuations": [{ "nextContinuationData": { "continuation": "NEXT" } }] } } }));
        assert_eq!(page.shelves[0].items.len(), 1);
        assert_eq!(page.continuation.as_deref(), Some("NEXT"));
    }

    #[test]
    fn parses_track_tabs_and_lyrics() {
        let tab = |id: Option<&str>| serde_json::json!({ "tabRenderer": { "endpoint": { "browseEndpoint": { "browseId": id } } } });
        let tabs = serde_json::json!({ "tabs": [tab(None), tab(Some("MPLYt_a")), tab(Some("MPTRt_b"))] });
        let response = serde_json::json!({ "contents": { "singleColumnMusicWatchNextResultsRenderer": {
            "tabbedRenderer": { "watchNextTabbedResultsRenderer": tabs } } } });
        let expected = TrackTabs { lyrics: Some("MPLYt_a".into()), related: Some("MPTRt_b".into()), track: None };
        assert_eq!(track_tabs(&response, "v1"), expected);
        let shelf = serde_json::json!({
            "description": { "runs": [{ "text": "bir\niki" }] }, "footer": { "runs": [{ "text": "Kaynak: X" }] } });
        let response = serde_json::json!({ "contents": { "sectionListRenderer": {
            "contents": [{ "musicDescriptionShelfRenderer": shelf }] } } });
        let expected = Lyrics { text: "bir\niki".into(), source: Some("Kaynak: X".into()) };
        assert_eq!(lyrics(&response), Some(expected));
        assert_eq!(lyrics(&Value::Null), None);
    }

    #[test]
    fn finds_the_track_or_its_other_version() {
        let item = |id: &str, title: &str, length: &str| {
            serde_json::json!({ "playlistPanelVideoRenderer": {
                "videoId": id, "title": { "runs": [{ "text": title }] }, "lengthText": { "runs": [{ "text": length }] },
                "shortBylineText": { "runs": [{ "text": "A" }, { "text": " ve " }, { "text": "B" }] } } })
        };
        let pair = serde_json::json!({ "playlistPanelVideoWrapperRenderer": {
            "primaryRenderer": item("song", "Şarkı", "4:05"),
            "counterpart": [{ "counterpartRenderer": item("video", "Klip", "1:00:01") }] } });
        let queue = serde_json::json!({ "musicQueueRenderer": { "content": { "playlistPanelRenderer": {
            "contents": [item("other", "Başka", "1:00"), pair, item("broken", "Canlı", "?")] } } } });
        let response = serde_json::json!({ "contents": { "singleColumnMusicWatchNextResultsRenderer": {
            "tabbedRenderer": { "watchNextTabbedResultsRenderer": { "tabs": [{ "tabRenderer": { "content": queue } }] } } } } });
        let track = |title: &str, duration| Some(Track { title: title.into(), artist: "A".into(), duration });
        assert_eq!(track_tabs(&response, "song").track, track("Şarkı", 245));
        assert_eq!(track_tabs(&response, "video").track, track("Klip", 3601));
        assert_eq!(track_tabs(&response, "broken").track, None);
    }

    #[test]
    fn durations_are_read_in_every_language() {
        assert_eq!((clock("4:05"), clock("1:02:03"), clock("4.05")), (Some(245), Some(3723), Some(245)));
        assert_eq!((clock("1.2"), clock("2026"), clock("Ft. 12"), clock("1.234")), (None, None, None, None));
    }

    #[test]
    fn unknown_responses_give_an_empty_page() {
        for json in ["null", "[]", "{\"contents\":[1,2]}", "{\"contents\":{\"singleColumnBrowseResultsRenderer\":{}}}"]
        {
            assert_eq!(page(&fixture(json)), Page::default());
        }
    }

    #[test]
    fn reads_library_subscription_and_like_state() {
        let album = json!({ "musicResponsiveHeaderRenderer": {
            "title": { "runs": [{ "text": "Albüm" }] },
            "buttons": [{ "toggleButtonRenderer": {
                "isToggled": true,
                "defaultServiceEndpoint": { "likeEndpoint": { "status": "LIKE", "target": { "playlistId": "OLAK" } } }
            } }]
        } });
        let expected = LibraryState { playlist_id: "OLAK".into(), saved: true };
        assert_eq!(header(&album).and_then(|header| header.library), Some(expected));

        let artist = json!({ "musicImmersiveHeaderRenderer": {
            "title": { "runs": [{ "text": "Sanatçı" }] },
            "subscriptionButton": { "subscribeButtonRenderer": { "channelId": "UC1", "subscribed": true } }
        } });
        let subscription = header(&artist).and_then(|header| header.subscription).unwrap_or_default();
        assert_eq!((subscription.channel_id.as_str(), subscription.subscribed), ("UC1", true));

        let menu =
            json!({ "menuRenderer": { "topLevelButtons": [{ "likeButtonRenderer": { "likeStatus": "LIKE" } }] } });
        assert_eq!((like_status(&menu), like_status(&Value::Null)), (Some(LikeStatus::Like), None));
    }

    #[test]
    fn reads_own_playlist_header() {
        let own = json!({ "musicEditablePlaylistDetailHeaderRenderer": {
            "playlistId": "PL1",
            "header": { "musicResponsiveHeaderRenderer": { "title": { "runs": [{ "text": "Listem" }] } } },
            "editHeader": { "musicPlaylistEditHeaderRenderer": { "privacy": "UNLISTED" } }
        } });
        let expected = EditablePlaylist { playlist_id: "PL1".into(), privacy: Privacy::Unlisted };
        assert_eq!(header(&own).and_then(|header| header.editable), Some(expected));
    }

    #[test]
    fn reads_the_signed_in_account() {
        let menu = |header: Value| json!({ "actions": [{ "openPopupAction": { "popup": { "multiPageMenuRenderer": { "header": header } } } }] });
        let found = account(&menu(json!({ "activeAccountHeaderRenderer": {
            "accountName": { "runs": [{ "text": "Örnek" }] },
            "channelHandle": { "runs": [{ "text": "@ornek" }] },
            "accountPhoto": { "thumbnails": [{ "url": "kucuk" }, { "url": "buyuk" }] } } })));
        let expected = Account { name: "Örnek".into(), detail: Some("@ornek".into()), photo: Some("buyuk".into()) };
        assert_eq!(found, Some(expected));
        // Oturum kapalıyken menüde hesap başlığı bulunmaz.
        assert_eq!(account(&menu(Value::Null)), None);
    }

    #[test]
    fn reads_playlist_options() {
        let response = json!({ "contents": [{ "addToPlaylistRenderer": { "playlists": [
            { "playlistAddToOptionRenderer": {
                "playlistId": "PL1", "title": { "runs": [{ "text": "Listem" }] }, "containsSelectedVideos": "ALL"
            } },
            { "playlistAddToOptionRenderer": { "title": { "runs": [{ "text": "Kimliksiz" }] } } }
        ] } }] });
        let options = playlist_options(&response);
        assert_eq!(options.len(), 1);
        assert!(options.first().is_some_and(|option| option.contains && option.title == "Listem"));
    }

    #[test]
    fn keeps_whether_an_item_is_a_song_or_a_clip() {
        let endpoint = serde_json::json!({ "watchEndpoint": { "videoId": "v1", "watchEndpointMusicSupportedConfigs": {
            "watchEndpointMusicConfig": { "musicVideoType": "MUSIC_VIDEO_TYPE_ATV" } } } });
        assert_eq!(with_endpoints(&[&endpoint]).video_type.as_deref(), Some("MUSIC_VIDEO_TYPE_ATV"));
        assert_eq!(
            play_target(&endpoint).and_then(|target| target.video_type).as_deref(),
            Some("MUSIC_VIDEO_TYPE_ATV")
        );
    }

    #[test]
    fn parses_speed_dial() {
        let song = serde_json::json!({ "lockupViewModel": {
            "contentImage": { "thumbnailViewModel": { "image": { "sources": [{ "url": "s" }, { "url": "l" }] },
                "overlays": [{ "thumbnailHoverOverlayViewModel": { "style": "THUMBNAIL_HOVER_OVERLAY_STYLE_COVER" } }] } },
            "metadata": { "lockupMetadataViewModel": { "title": { "content": "Şarkı" } } },
            "rendererContext": { "commandContext": { "onTap": { "innertubeCommand": { "watchEndpoint": {
                "videoId": "v1", "watchEndpointMusicSupportedConfigs": {
                    "watchEndpointMusicConfig": { "musicVideoType": "MUSIC_VIDEO_TYPE_ATV" } } } } } } } } });
        let list = serde_json::json!({ "lockupViewModel": {
            "contentImage": { "thumbnailViewModel": { "overlays": [
                { "thumbnailOverlayBadgeViewModel": {} },
                { "thumbnailHoverOverlayViewModel": { "rendererContext": { "commandContext": { "onTap": {
                    "innertubeCommand": { "watchPlaylistEndpoint": { "playlistId": "LM" } } } } } } }] } },
            "metadata": { "lockupMetadataViewModel": { "title": { "content": "Liste" } } },
            "rendererContext": { "commandContext": { "onTap": { "innertubeCommand": {
                "browseEndpoint": { "browseId": "VLLM" } } } } } } });
        let page = page(&serde_json::json!({ "contents": { "sectionListRenderer": { "contents": [
            { "musicGridCarouselShelfViewModel": {
                "header": { "sectionHeaderViewModel": { "headline": { "content": "Hızlı arama" } } },
                "contents": [list, song],
                "headerTrailingButton": { "buttonViewModel": { "title": "Geçmiş", "onTap": { "innertubeCommand": {
                    "browseEndpoint": { "browseId": "FEmusic_history" } } } } } } }] } } }));
        let shelf = &page.shelves[0];
        assert_eq!((shelf.layout, shelf.title.as_deref()), (ShelfLayout::SpeedDial, Some("Hızlı arama")));
        assert_eq!(shelf.more_label.as_deref(), Some("Geçmiş"));
        let (list, song) = (&shelf.items[0], &shelf.items[1]);
        assert_eq!((list.kind, list.playlist_id.as_deref(), list.pinned), (ItemKind::Playlist, Some("LM"), true));
        assert_eq!((song.kind, song.video_id.as_deref(), song.pinned), (ItemKind::Track, Some("v1"), false));
        assert_eq!((song.thumbnail.as_deref(), song.link.is_none()), (Some("l"), true));
    }

    #[test]
    fn own_playlist_can_be_played() {
        let header = serde_json::json!({ "musicEditablePlaylistDetailHeaderRenderer": {
            "playlistId": "PL1", "header": { "musicResponsiveHeaderRenderer": {
                "title": { "runs": [{ "text": "Liste" }] },
                "buttons": [{ "musicPlayButtonRenderer": { "onTapCommandEntityKey": "k" } }],
                "facepile": { "avatarStackViewModel": { "text": { "content": "Ad" }, "avatars": [
                    { "avatarViewModel": { "image": { "sources": [{ "url": "u" }] } } }] } } } } } });
        let row = serde_json::json!({ "musicResponsiveListItemRenderer": { "flexColumns": [
            { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Şarkı" }] } } }] } });
        let mut page = page(&serde_json::json!({ "contents": { "sectionListRenderer": { "contents": [
            header, { "musicPlaylistShelfRenderer": { "contents": [row] } }] } } }));
        complete_playlist(&mut page, "VLPL1");
        let header = page.header.unwrap_or_default();
        assert_eq!(header.play.and_then(|target| target.playlist_id).as_deref(), Some("PL1"));
        assert!(header.shuffle.is_some_and(|target| target.params.is_some()));
        assert_eq!(header.owner.map(|owner| (owner.name, owner.photo)), Some(("Ad".into(), Some("u".into()))));
    }

    #[test]
    fn guide_lists_playlists_only() {
        let entry = |id: &str| {
            serde_json::json!({ "guideEntryRenderer": {
            "navigationEndpoint": { "browseEndpoint": { "browseId": id } },
            "formattedTitle": { "runs": [{ "text": id }] } } })
        };
        let page = guide(&serde_json::json!({ "items": [
            { "guideSectionRenderer": { "items": [entry("FEmusic_home")] } },
            { "guideSectionRenderer": { "items": [entry("VLLM"), entry("VLSE")] } }] }));
        let titles: Vec<_> = page.shelves[0].items.iter().map(|item| item.title.as_str()).collect();
        assert_eq!(titles, ["VLLM", "VLSE"]);
    }
}
