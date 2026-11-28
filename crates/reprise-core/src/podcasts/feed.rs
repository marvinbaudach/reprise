//! RSS and Atom feed parsing.

use chrono::DateTime;
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

use super::PodcastError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedFeed {
    pub title: Option<String>,
    pub author: Option<String>,
    pub description: Option<String>,
    pub image_url: Option<String>,
    pub episodes: Vec<ParsedEpisode>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedEpisode {
    pub guid: String,
    pub title: String,
    pub image_url: Option<String>,
    pub audio_url: String,
    pub page_url: Option<String>,
    pub published_at: Option<i64>,
    pub duration_secs: Option<i64>,
}

#[derive(Default)]
struct EpisodeBuilder {
    guid: Option<String>,
    video_id: Option<String>,
    title: Option<String>,
    image_url: Option<String>,
    audio_enclosure: Option<String>,
    fallback_enclosure: Option<String>,
    page_url: Option<String>,
    published_at: Option<i64>,
    duration_secs: Option<i64>,
}

impl EpisodeBuilder {
    fn enclosure(&mut self, url: String, content_type: Option<&str>) {
        if self.fallback_enclosure.is_none() {
            self.fallback_enclosure = Some(url.clone());
        }
        if content_type.is_some_and(|value| value.starts_with("audio/"))
            && self.audio_enclosure.is_none()
        {
            self.audio_enclosure = Some(url);
        }
    }

    fn finish(self) -> Option<ParsedEpisode> {
        let youtube_watch_url = self
            .video_id
            .as_ref()
            .map(|id| format!("https://www.youtube.com/watch?v={id}"));
        let audio_url = youtube_watch_url
            .or(self.audio_enclosure)
            .or(self.fallback_enclosure)?;
        let title = self
            .title
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())?;
        Some(ParsedEpisode {
            guid: self
                .video_id
                .filter(|value| !value.trim().is_empty())
                .or(self.guid)
                .unwrap_or_else(|| audio_url.clone()),
            title,
            image_url: self.image_url,
            audio_url,
            page_url: self.page_url,
            published_at: self.published_at,
            duration_secs: self.duration_secs,
        })
    }
}

pub fn parse_feed(xml: &str, limit: usize) -> Result<ParsedFeed, PodcastError> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    reader.config_mut().check_end_names = true;

    let mut path = Vec::<String>::new();
    let mut title = None;
    let mut author = None;
    let mut description = None;
    let mut image_url = None;
    let mut episode = None::<EpisodeBuilder>;
    let mut episodes = Vec::new();
    // One element's text, assembled from every text, CDATA and entity segment
    // between its start and end tag. Reading only the first segment is what
    // truncated titles at the first `&amp;`; appending straight into the target
    // field instead would merge sibling elements that map to the same field
    // (`<itunes:author>` next to `<author>`) into one run-on string.
    let mut text_buffer = String::new();

    loop {
        match reader.read_event().map_err(parse_error)? {
            Event::Start(element) => {
                let name = local_name(element.name().as_ref()).to_owned();
                handle_element(&name, &element, &mut episode, &mut image_url)?;
                if matches!(name.as_str(), "item" | "entry") {
                    episode = Some(EpisodeBuilder::default());
                }
                path.push(name);
                text_buffer.clear();
            }
            Event::Empty(element) => {
                let name = local_name(element.name().as_ref()).to_owned();
                handle_element(&name, &element, &mut episode, &mut image_url)?;
            }
            Event::Text(text) => {
                text_buffer.push_str(&text);
            }
            Event::CData(text) => {
                text_buffer.push_str(&super::feed_text::decode_html_entities(&text));
            }
            Event::GeneralRef(reference) => {
                text_buffer.push_str(&resolve_reference(&reference)?);
            }
            Event::End(element) => {
                let name = local_name(element.name().as_ref()).to_owned();
                let text = std::mem::take(&mut text_buffer);
                if !text.trim().is_empty() {
                    handle_text(
                        &path,
                        text.trim(),
                        &mut title,
                        &mut author,
                        &mut description,
                        &mut episode,
                        &mut image_url,
                    );
                }
                if matches!(name.as_str(), "item" | "entry") {
                    if limit == 0 || episodes.len() < limit {
                        if let Some(parsed) = episode.take().and_then(EpisodeBuilder::finish) {
                            episodes.push(parsed);
                        }
                    } else {
                        episode = None;
                    }
                }
                path.pop();
            }
            Event::Eof => {
                if !path.is_empty() {
                    return Err(PodcastError::Parse("unexpected end of feed".to_owned()));
                }
                break;
            }
            _ => {}
        }
    }

    let title = title
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| PodcastError::Parse("feed has no title".to_owned()))?;
    Ok(ParsedFeed {
        title: Some(title),
        author: author
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty()),
        description: description
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty()),
        image_url,
        episodes,
    })
}

fn handle_element(
    name: &str,
    element: &BytesStart<'_>,
    episode: &mut Option<EpisodeBuilder>,
    image_url: &mut Option<String>,
) -> Result<(), PodcastError> {
    let attributes = attributes(element)?;
    match name {
        "enclosure" => {
            if let Some(builder) = episode {
                if let Some(url) = attribute(&attributes, "url") {
                    builder.enclosure(url.to_owned(), attribute(&attributes, "type"));
                }
            }
        }
        "link" => {
            if let (Some(builder), Some(href)) = (episode, attribute(&attributes, "href")) {
                let rel = attribute(&attributes, "rel");
                let content_type = attribute(&attributes, "type");
                if rel == Some("enclosure") {
                    builder.enclosure(href.to_owned(), content_type);
                } else if rel.is_none() || rel == Some("alternate") {
                    builder.page_url.get_or_insert_with(|| href.to_owned());
                }
            }
        }
        "image" => {
            if let Some(builder) = episode {
                if let Some(url) =
                    attribute(&attributes, "href").or_else(|| attribute(&attributes, "url"))
                {
                    builder.image_url.get_or_insert_with(|| url.to_owned());
                }
            } else if let Some(url) = attribute(&attributes, "href") {
                image_url.get_or_insert_with(|| url.to_owned());
            }
        }
        "thumbnail" => {
            if let (Some(builder), Some(url)) = (episode, attribute(&attributes, "url")) {
                builder.image_url.get_or_insert_with(|| url.to_owned());
            }
        }
        _ => {}
    }
    Ok(())
}

fn handle_text(
    path: &[String],
    value: &str,
    title: &mut Option<String>,
    author: &mut Option<String>,
    description: &mut Option<String>,
    episode: &mut Option<EpisodeBuilder>,
    image_url: &mut Option<String>,
) {
    let current = path.last().map(String::as_str).unwrap_or_default();
    if let Some(builder) = episode {
        match current {
            "title" => {
                builder.title.get_or_insert_with(|| value.to_owned());
            }
            "guid" | "id" => {
                builder.guid.get_or_insert_with(|| value.to_owned());
            }
            "videoId" => {
                builder.video_id.get_or_insert_with(|| value.to_owned());
            }
            "link" => {
                builder.page_url.get_or_insert_with(|| value.to_owned());
            }
            "pubDate" | "published" | "updated" => {
                if let Some(timestamp) = parse_published_at(value) {
                    builder.published_at.get_or_insert(timestamp);
                }
            }
            "duration" => {
                if let Some(duration) = parse_duration(value) {
                    builder.duration_secs.get_or_insert(duration);
                }
            }
            _ => {}
        };
        return;
    }

    match current {
        "title" => {
            title.get_or_insert_with(|| value.to_owned());
        }
        "author" => {
            author.get_or_insert_with(|| value.to_owned());
        }
        "description" => {
            description.get_or_insert_with(|| value.to_owned());
        }
        "name"
            if path
                .iter()
                .rev()
                .nth(1)
                .is_some_and(|parent| parent == "author") =>
        {
            author.get_or_insert_with(|| value.to_owned());
        }
        "url"
            if image_url.is_none()
                && path
                    .iter()
                    .rev()
                    .nth(1)
                    .is_some_and(|parent| parent == "image") =>
        {
            *image_url = Some(value.to_owned());
        }
        _ => {}
    }
}

/// Resolves one `&…;` reference, and never fails the document over it.
///
/// `quick-xml` reports every reference as a `GeneralRef`, whether or not the
/// document declares it — and real feeds carry undeclared HTML entities
/// (`&nbsp;`, `&mdash;`, `&hellip;`) in fields this parser never reads, above
/// all `<description>`. Returning an error there would fail the whole feed, and
/// with it the whole subscription refresh, over a character that never reaches
/// the UI. So the predefined XML entities and the handful of HTML ones that
/// actually turn up in titles are resolved, and anything else is kept verbatim
/// as it was written — visible if it ever does land in a title, but never fatal.
fn resolve_reference(reference: &quick_xml::events::BytesRef<'_>) -> Result<String, PodcastError> {
    Ok(
        match super::feed_text::decode_reference(reference.as_ref()) {
            Some(value) => value.to_string(),
            None => {
                let other = reference.as_ref();
                tracing::debug!(entity = %other, "feed uses an undeclared XML entity; kept verbatim");
                format!("&{other};")
            }
        },
    )
}

#[must_use]
pub fn parse_duration(value: &str) -> Option<i64> {
    let parts = value
        .trim()
        .split(':')
        .map(str::parse::<i64>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if parts.is_empty() || parts.len() > 3 || parts.iter().any(|part| *part < 0) {
        return None;
    }
    match parts.as_slice() {
        [seconds] => Some(*seconds),
        [minutes, seconds] if *seconds < 60 => minutes.checked_mul(60)?.checked_add(*seconds),
        [hours, minutes, seconds] if *minutes < 60 && *seconds < 60 => hours
            .checked_mul(3_600)?
            .checked_add(minutes.checked_mul(60)?)?
            .checked_add(*seconds),
        _ => None,
    }
}

fn parse_published_at(value: &str) -> Option<i64> {
    DateTime::parse_from_rfc2822(value)
        .or_else(|_| DateTime::parse_from_rfc3339(value))
        .ok()
        .map(|date| date.timestamp())
}

fn local_name(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn attributes(element: &BytesStart<'_>) -> Result<Vec<(String, String)>, PodcastError> {
    element
        .attributes()
        .map(|attribute| {
            let attribute = attribute.map_err(parse_error)?;
            let key = local_name(attribute.key.as_ref()).to_owned();
            let value = attribute
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map_err(parse_error)?
                .into_owned();
            Ok((key, value))
        })
        .collect()
}

fn attribute<'a>(attributes: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attributes
        .iter()
        .find_map(|(candidate, value)| (candidate == key).then_some(value.as_str()))
}

fn parse_error(error: impl std::fmt::Display) -> PodcastError {
    PodcastError::Parse(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rss_feed_keeps_audio_items_and_uses_enclosure_as_guid_fallback() {
        let parsed = parse_feed(
            r#"<?xml version="1.0"?>
            <rss xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd">
              <channel>
                <title>Systems Weekly</title><itunes:author>Ada</itunes:author>
                <itunes:image href="https://example.test/show.jpg"/>
                <item>
                  <title>Episode 2</title>
                  <enclosure url="https://example.test/two.mp3" type="audio/mpeg"/>
                  <pubDate>Wed, 22 Jul 2026 10:00:00 +0000</pubDate>
                  <itunes:duration>1:15:33</itunes:duration>
                </item>
                <item><title>Web only</title><link>https://example.test/post</link></item>
              </channel>
            </rss>"#,
            25,
        )
        .unwrap();

        assert_eq!(parsed.title.as_deref(), Some("Systems Weekly"));
        assert_eq!(parsed.author.as_deref(), Some("Ada"));
        assert_eq!(
            parsed.image_url.as_deref(),
            Some("https://example.test/show.jpg")
        );
        assert_eq!(parsed.episodes.len(), 1);
        assert_eq!(parsed.episodes[0].guid, "https://example.test/two.mp3");
        assert_eq!(parsed.episodes[0].duration_secs, Some(4_533));
        assert!(parsed.episodes[0].published_at.is_some());
    }

    #[test]
    fn item_titles_accumulate_entity_and_cdata_segments_without_truncation() {
        let parsed = parse_feed(
            r#"<rss><channel><title>Show</title><item>
              <title>Fish &amp; <![CDATA[Chips (After Dark)]]></title>
              <guid>segmented</guid>
              <enclosure url="https://example.test/segmented.mp3" type="audio/mpeg"/>
            </item></channel></rss>"#,
            10,
        )
        .unwrap();

        assert_eq!(parsed.episodes[0].title, "Fish & Chips (After Dark)");
    }

    #[test]
    fn item_titles_decode_named_numeric_and_cdata_segments_together() {
        let parsed = parse_feed(
            r#"<rss><channel><title>Show</title><item>
              <title>AT&amp;T &#8211; <![CDATA[Live & Loud]]></title>
              <enclosure url="https://example.test/live.mp3" type="audio/mpeg"/>
            </item></channel></rss>"#,
            10,
        )
        .unwrap();

        assert_eq!(parsed.episodes[0].title, "AT&T – Live & Loud");
    }

    #[test]
    fn pod_27_titles_never_keep_an_entity() {
        let parsed = parse_feed(
            r#"<rss><channel>
              <title><![CDATA[Gülsha &amp; Maja Podcast]]></title>
              <author><![CDATA[Gülsha &#8217; Maja]]></author>
              <description><![CDATA[Talk &Auml; more &amp; more]]></description>
              <item>
                <title><![CDATA[Rock &amp; Roll &#8217; forever]]></title>
                <enclosure url="https://example.test/episode.mp3" type="audio/mpeg"/>
              </item>
            </channel></rss>"#,
            10,
        )
        .unwrap();

        assert_eq!(parsed.title.as_deref(), Some("Gülsha & Maja Podcast"));
        assert_eq!(parsed.author.as_deref(), Some("Gülsha ’ Maja"));
        assert_eq!(parsed.description.as_deref(), Some("Talk Ä more & more"));
        assert_eq!(parsed.episodes[0].title, "Rock & Roll ’ forever");
    }

    #[test]
    fn plain_xml_text_is_decoded_once_while_cdata_entities_are_decoded_once() {
        let parsed = parse_feed(
            r#"<rss><channel>
              <title>5 &amp;amp; 10</title>
              <author><![CDATA[Gülsha &amp; Maja]]></author>
            </channel></rss>"#,
            10,
        )
        .unwrap();

        assert_eq!(parsed.title.as_deref(), Some("5 &amp; 10"));
        assert_eq!(parsed.author.as_deref(), Some("Gülsha & Maja"));
    }

    #[test]
    fn illegal_numeric_references_stay_literal_in_xml_and_cdata() {
        let parsed = parse_feed(
            r#"<rss><channel>
              <title>XML&#0;title</title>
              <author><![CDATA[CDATA&#x1f;author]]></author>
            </channel></rss>"#,
            10,
        )
        .unwrap();

        assert_eq!(parsed.title.as_deref(), Some("XML&#0;title"));
        assert_eq!(parsed.author.as_deref(), Some("CDATA&#x1f;author"));
    }

    /// Real feeds carry undeclared HTML entities (`&nbsp;`, `&mdash;`, …) in
    /// fields this parser never reads, above all `<description>`. Refusing the
    /// whole document over one of them would fail the entire subscription
    /// refresh over a field that does not even reach the UI, so an entity that
    /// is not resolvable is kept verbatim instead of aborting the parse.
    #[test]
    fn an_unresolvable_entity_never_fails_the_whole_feed() {
        let parsed = parse_feed(
            r#"<rss><channel><title>Show</title><item>
              <title>Deep Dive</title>
              <description>Spaced&nbsp;out &mdash; part two</description>
              <guid>entity</guid>
              <enclosure url="https://example.test/entity.mp3" type="audio/mpeg"/>
            </item></channel></rss>"#,
            10,
        )
        .expect("an unknown entity in an unread field must not fail the feed");

        assert_eq!(parsed.episodes.len(), 1);
        assert_eq!(parsed.episodes[0].title, "Deep Dive");
    }

    /// Accumulation must be per element instance. Appending into the shared
    /// target field instead would merge two sibling elements that map to the
    /// same field — `<itunes:author>` next to `<author>` is the common case —
    /// into one run-on string, and would leave `<link>`/`<guid>` truncated at
    /// the first entity because those still took only their first segment.
    #[test]
    fn element_text_is_accumulated_per_element_and_never_merged_across_siblings() {
        let parsed = parse_feed(
            r#"<rss><channel>
              <title>Show</title>
              <itunes:author>Ada</itunes:author>
              <author>Ada Lovelace</author>
              <item>
                <title>Episode</title>
                <link>https://example.test/ep?a=1&amp;b=2</link>
                <guid>id&amp;one</guid>
                <enclosure url="https://example.test/ep.mp3" type="audio/mpeg"/>
              </item>
            </channel></rss>"#,
            10,
        )
        .unwrap();

        assert_eq!(parsed.author.as_deref(), Some("Ada"));
        assert_eq!(
            parsed.episodes[0].page_url.as_deref(),
            Some("https://example.test/ep?a=1&b=2")
        );
        assert_eq!(parsed.episodes[0].guid, "id&one");
    }

    #[test]
    fn rss_items_keep_itunes_and_media_episode_artwork() {
        let parsed = parse_feed(
            r#"<rss xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd"
                     xmlns:media="http://search.yahoo.com/mrss/">
              <channel><title>Show</title>
                <item><title>iTunes art</title><guid>itunes</guid>
                  <itunes:image href="https://images.test/itunes.jpg"/>
                  <enclosure url="https://example.test/itunes.mp3" type="audio/mpeg"/>
                </item>
                <item><title>Media art</title><guid>media</guid>
                  <media:thumbnail url="https://images.test/media.jpg"/>
                  <enclosure url="https://example.test/media.mp3" type="audio/mpeg"/>
                </item>
              </channel>
            </rss>"#,
            10,
        )
        .unwrap();

        assert_eq!(
            parsed.episodes[0].image_url.as_deref(),
            Some("https://images.test/itunes.jpg")
        );
        assert_eq!(
            parsed.episodes[1].image_url.as_deref(),
            Some("https://images.test/media.jpg")
        );
    }

    #[test]
    fn atom_feed_reads_namespaced_fields_and_honors_limit() {
        let parsed = parse_feed(
            r#"<feed xmlns="http://www.w3.org/2005/Atom">
              <title>Atom Show</title><author><name>Lin</name></author>
              <entry><id>one</id><title>One</title>
                <link rel="enclosure" type="audio/ogg" href="https://e.test/1.ogg"/>
                <published>2026-07-22T10:00:00Z</published>
              </entry>
              <entry><id>two</id><title>Two</title>
                <link rel="enclosure" href="https://e.test/2.mp3"/>
              </entry>
            </feed>"#,
            1,
        )
        .unwrap();
        assert_eq!(parsed.author.as_deref(), Some("Lin"));
        assert_eq!(parsed.episodes.len(), 1);
        assert_eq!(parsed.episodes[0].guid, "one");
    }

    #[test]
    fn zero_limit_imports_every_episode() {
        let parsed = parse_feed(
            r#"<rss><channel><title>Complete Show</title>
              <item><title>One</title><guid>one</guid>
                <enclosure url="https://e.test/1.mp3" type="audio/mpeg"/></item>
              <item><title>Two</title><guid>two</guid>
                <enclosure url="https://e.test/2.mp3" type="audio/mpeg"/></item>
              <item><title>Three</title><guid>three</guid>
                <enclosure url="https://e.test/3.mp3" type="audio/mpeg"/></item>
            </channel></rss>"#,
            0,
        )
        .unwrap();

        assert_eq!(
            parsed
                .episodes
                .iter()
                .map(|episode| episode.guid.as_str())
                .collect::<Vec<_>>(),
            vec!["one", "two", "three"]
        );
    }

    #[test]
    fn pod_10_youtube_atom_entries_use_video_ids_as_durable_watch_urls() {
        let parsed = parse_feed(
            r#"<feed xmlns="http://www.w3.org/2005/Atom"
                     xmlns:yt="http://www.youtube.com/xml/schemas/2015">
              <title>Long-form uploads</title>
              <entry>
                <id>yt:video:newest-video</id>
                <yt:videoId>newest-video</yt:videoId>
                <title>Newest long mix</title>
                <media:thumbnail xmlns:media="http://search.yahoo.com/mrss/"
                  url="https://images.test/youtube.jpg"/>
                <link rel="alternate" href="https://www.youtube.com/watch?v=newest-video"/>
                <published>2026-07-28T08:00:00Z</published>
              </entry>
            </feed>"#,
            15,
        )
        .unwrap();

        assert_eq!(parsed.episodes.len(), 1);
        assert_eq!(parsed.episodes[0].guid, "newest-video");
        assert_eq!(
            parsed.episodes[0].audio_url,
            "https://www.youtube.com/watch?v=newest-video"
        );
        assert_eq!(parsed.episodes[0].published_at, Some(1_785_225_600));
        assert_eq!(
            parsed.episodes[0].image_url.as_deref(),
            Some("https://images.test/youtube.jpg")
        );
    }

    #[test]
    fn duration_parser_accepts_podcast_conventions() {
        assert_eq!(parse_duration("4533"), Some(4_533));
        assert_eq!(parse_duration("75:33"), Some(4_533));
        assert_eq!(parse_duration("1:15:33"), Some(4_533));
        assert_eq!(parse_duration("1:99:00"), None);
        assert_eq!(parse_duration("garbage"), None);
    }

    #[test]
    fn malformed_xml_is_a_parse_error() {
        assert!(matches!(
            parse_feed("<rss><channel><title>Broken", 10),
            Err(PodcastError::Parse(_))
        ));
    }

    #[test]
    fn invalid_publication_date_is_kept_as_unknown() {
        let parsed = parse_feed(
            r#"<rss><channel><title>Show</title><item>
              <title>Undated</title>
              <guid>undated</guid>
              <pubDate>sometime soon</pubDate>
              <enclosure url="https://example.test/undated.mp3" type="audio/mpeg"/>
            </item></channel></rss>"#,
            10,
        )
        .unwrap();

        assert_eq!(parsed.episodes[0].published_at, None);
    }
}

#[cfg(test)]
#[path = "feed_dates_tests.rs"]
mod date_tests;
